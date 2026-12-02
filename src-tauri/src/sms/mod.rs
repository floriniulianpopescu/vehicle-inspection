//! Reviewed, paced SMS sending through an Android phone.

mod gateway;
mod pending;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;

use crate::backup::credentials;
use crate::backup::secrets::Secret;
use crate::data::AppError;
use crate::db::Database;
use gateway::Gateway;
use pending::{CHANNEL_SMS, CHANNEL_WHATSAPP};
use crate::whatsapp;
pub use pending::{
    CustomMessage, HistoryFilter, OneMessage, MessageImage, PendingMessage, SentMessage, Template, custom_messages,
    delete_custom_message, delete_failed, history, remove_custom_image, save_custom_image, save_custom_message,
    save_template, templates,
};
use pending::{DEFAULT_REMINDER_DAYS, MAX_REMINDER_DAYS};

/// Seconds between the start of one message and the next. Fewer than 30 risks the phone's
/// carrier treating the station as spam.
pub const MIN_INTERVAL_SECONDS: u64 = 30;
/// WhatsApp is stricter with automated messages, so greetings start with a longer pause.
const DEFAULT_WHATSAPP_INTERVAL_SECONDS: u64 = 60;
pub const MAX_INTERVAL_SECONDS: u64 = 3600;
const PROGRESS_EVENT: &str = "sms-progress";

#[cfg(debug_assertions)]
const INTERVAL_OVERRIDE_VAR: &str = "VEHICLE_INSPECTION_SMS_INTERVAL_MS";

type Result<T> = std::result::Result<T, AppError>;

#[derive(Serialize, Deserialize, Clone)]
#[serde(default, rename_all = "camelCase")]
struct StoredSettings {
    address: String,
    username: String,
    /// How many days ahead an inspection reminder is offered.
    reminder_days: i64,
    /// Seconds between SMS messages, chosen before each send.
    interval_seconds: u64,
    /// Seconds between WhatsApp greetings, chosen before each send.
    whatsapp_interval_seconds: u64,
}

impl Default for StoredSettings {
    fn default() -> Self {
        Self {
            address: String::new(),
            username: String::new(),
            reminder_days: DEFAULT_REMINDER_DAYS,
            interval_seconds: MIN_INTERVAL_SECONDS,
            whatsapp_interval_seconds: DEFAULT_WHATSAPP_INTERVAL_SECONDS,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GatewaySettings {
    address: String,
    username: String,
    has_password: bool,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct SendProgress {
    active: bool,
    total: usize,
    done: usize,
    sent: usize,
    failed: usize,
    error: Option<String>,
}

pub struct SmsService {
    settings_path: PathBuf,
    settings: Mutex<StoredSettings>,
    progress: Mutex<SendProgress>,
    stop_requested: AtomicBool,
    stop_signal: Notify,
    /// Whether a phone password is saved, once known. Asking the system password store is slow,
    /// and the Auto SMS page needs this every time it opens.
    has_password: Mutex<Option<bool>>,
}

fn lock_error<T>(error: std::sync::PoisonError<T>) -> AppError {
    AppError::from_message(error.to_string())
}

/// A random extra wait added to the pause before each message, in seconds, so the messages do
/// not go out at a fixed rhythm that WhatsApp or the phone network could spot.
pub const JITTER_SECONDS: (u64, u64) = (5, 15);

/// A fresh random extra wait, between `JITTER_SECONDS`.
fn jitter() -> Duration {
    // Tests that shorten the pause do not want it stretched again.
    #[cfg(debug_assertions)]
    if std::env::var(INTERVAL_OVERRIDE_VAR).is_ok() {
        return Duration::ZERO;
    }
    let (low, high) = JITTER_SECONDS;
    let mut random = [0u8; 8];
    if getrandom::fill(&mut random).is_err() {
        return Duration::from_secs((low + high) / 2);
    }
    let span_ms = (high - low) * 1000;
    Duration::from_millis(low * 1000 + u64::from_le_bytes(random) % (span_ms + 1))
}

fn send_interval(seconds: u64) -> Duration {
    #[cfg(debug_assertions)]
    if let Some(milliseconds) =
        std::env::var(INTERVAL_OVERRIDE_VAR).ok().and_then(|value| value.parse().ok())
    {
        return Duration::from_millis(milliseconds);
    }
    Duration::from_secs(seconds)
}

impl SmsService {
    pub fn new(data_dir: &Path) -> Self {
        let settings_path = data_dir.join("sms-settings.json");
        let settings = fs::read(&settings_path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            settings_path,
            settings: Mutex::new(settings),
            progress: Mutex::new(SendProgress::default()),
            stop_requested: AtomicBool::new(false),
            stop_signal: Notify::new(),
            has_password: Mutex::new(None),
        }
    }

    fn stored(&self) -> Result<StoredSettings> {
        Ok(self.settings.lock().map_err(lock_error)?.clone())
    }

    fn store(&self, next: StoredSettings) -> Result<()> {
        let text = serde_json::to_vec_pretty(&next).map_err(|e| AppError::from_message(e.to_string()))?;
        let temporary = self.settings_path.with_extension("json.tmp");
        fs::write(&temporary, text)
            .and_then(|()| fs::rename(&temporary, &self.settings_path))
            .map_err(|e| AppError::from_message(e.to_string()))?;
        *self.settings.lock().map_err(lock_error)? = next;
        Ok(())
    }

    /// Claims the single send slot, or fails if a batch is already running.
    fn begin(&self, total: usize) -> Result<()> {
        let mut progress = self.progress.lock().map_err(lock_error)?;
        if progress.active {
            return Err(AppError::code("sms_busy"));
        }
        *progress = SendProgress { active: true, total, ..SendProgress::default() };
        self.stop_requested.store(false, Ordering::SeqCst);
        Ok(())
    }
}

pub async fn gateway_settings(app: &AppHandle) -> Result<GatewaySettings> {
    let service = app.state::<SmsService>();
    let stored = service.stored()?;
    let known = *service.has_password.lock().map_err(lock_error)?;
    let has_password = match known {
        Some(known) => known,
        None => {
            let found = credentials(|| Secret::SmsGatewayPassword.get()).await?.is_some();
            *service.has_password.lock().map_err(lock_error)? = Some(found);
            found
        }
    };
    Ok(GatewaySettings { address: stored.address, username: stored.username, has_password })
}

/// Leaves the saved password alone when none is given.
pub async fn save_gateway_settings(
    app: &AppHandle,
    address: String,
    username: String,
    password: Option<String>,
) -> Result<GatewaySettings> {
    gateway::normalize_address(&address)?;
    let username = username.trim().to_string();
    if username.is_empty() {
        return Err(AppError::code("required_fields"));
    }
    let service = app.state::<SmsService>();
    if let Some(password) = password.filter(|value| !value.is_empty()) {
        credentials(move || Secret::SmsGatewayPassword.set(&password)).await?;
        *service.has_password.lock().map_err(lock_error)? = Some(true);
    }
    let next = StoredSettings { address: address.trim().to_string(), username, ..service.stored()? };
    service.store(next)?;
    gateway_settings(app).await
}

async fn open_gateway(app: &AppHandle) -> Result<Gateway> {
    let stored = app.state::<SmsService>().stored()?;
    let password = credentials(|| Secret::SmsGatewayPassword.get()).await?;
    match password {
        Some(password) if !stored.address.is_empty() && !stored.username.is_empty() => {
            Gateway::new(&stored.address, stored.username, password)
        }
        _ => Err(AppError::code("sms_not_configured")),
    }
}

pub async fn test_gateway(app: &AppHandle) -> Result<()> {
    open_gateway(app).await?.check().await
}

pub fn reminder_days(app: &AppHandle) -> Result<i64> {
    Ok(app.state::<SmsService>().stored()?.reminder_days.clamp(1, MAX_REMINDER_DAYS))
}

pub fn set_reminder_days(app: &AppHandle, days: i64) -> Result<()> {
    if !(1..=MAX_REMINDER_DAYS).contains(&days) {
        return Err(AppError::code("invalid_days"));
    }
    let service = app.state::<SmsService>();
    let mut next = service.stored()?;
    next.reminder_days = days;
    service.store(next)
}

/// The last pause used for this channel ("sms" or "whatsapp").
pub fn interval_seconds(app: &AppHandle, channel: &str) -> Result<u64> {
    let stored = app.state::<SmsService>().stored()?;
    let seconds =
        if channel == CHANNEL_WHATSAPP { stored.whatsapp_interval_seconds } else { stored.interval_seconds };
    Ok(seconds.clamp(MIN_INTERVAL_SECONDS, MAX_INTERVAL_SECONDS))
}

pub fn pending_messages(app: &AppHandle) -> Result<Vec<PendingMessage>> {
    let days = reminder_days(app)?;
    app.state::<Database>().with(|conn| pending::pending(conn, days))
}

/// Deletes the failed attempts of these listed messages (by their keys), so they show as not
/// sent again. Returns how many attempts went.
pub fn delete_failed_listed(app: &AppHandle, keys: &[String]) -> Result<usize> {
    let listed = pending_messages(app)?;
    let chosen: Vec<&PendingMessage> = listed.iter().filter(|message| keys.contains(&message.key)).collect();
    app.state::<Database>().with(|conn| pending::delete_failed_listed(conn, &chosen))
}

pub fn progress(app: &AppHandle) -> Result<SendProgress> {
    Ok(app.state::<SmsService>().progress.lock().map_err(lock_error)?.clone())
}

fn update_progress(app: &AppHandle, change: impl FnOnce(&mut SendProgress)) -> Result<()> {
    let snapshot = {
        let service = app.state::<SmsService>();
        let mut progress = service.progress.lock().map_err(lock_error)?;
        change(&mut progress);
        progress.clone()
    };
    let _ = app.emit(PROGRESS_EVENT, snapshot);
    Ok(())
}

/// The channel a pending message's key goes through: only reminders marked for SMS use SMS.
fn channel_of_key(key: &str) -> &'static str {
    if key.starts_with(&format!("inspection:{CHANNEL_SMS}:")) { CHANNEL_SMS } else { CHANNEL_WHATSAPP }
}

/// Starts sending in the background and returns immediately.
pub async fn start_sending(app: &AppHandle, keys: Vec<String>, interval_seconds: u64) -> Result<()> {
    if !(MIN_INTERVAL_SECONDS..=MAX_INTERVAL_SECONDS).contains(&interval_seconds) {
        return Err(AppError::code("invalid_interval"));
    }
    if keys.is_empty() {
        return Ok(());
    }
    // Each channel is checked only if the batch uses it.
    let by_sms = |key: &String| channel_of_key(key) == CHANNEL_SMS;
    // Remembered per channel as the starting value for the next send.
    let service = app.state::<SmsService>();
    let mut next = service.stored()?;
    if keys.iter().all(by_sms) {
        next.interval_seconds = interval_seconds;
    } else {
        next.whatsapp_interval_seconds = interval_seconds;
    }
    service.store(next)?;
    let gateway = if keys.iter().any(by_sms) {
        let gateway = open_gateway(app).await?;
        gateway.check().await?;
        Some(gateway)
    } else {
        None
    };
    if keys.iter().any(|key| !by_sms(key)) {
        whatsapp::ensure_ready(app).await?;
    }
    app.state::<SmsService>().begin(keys.len())?;
    update_progress(app, |_| {})?;

    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let interval = send_interval(interval_seconds);
        let error = send_batch(&app, gateway.as_ref(), &keys, interval).await.err();
        let _ = update_progress(&app, |progress| {
            progress.active = false;
            progress.error = error.map(|code| code.as_str().to_string());
        });
    });
    Ok(())
}

/// True if the wait ended because staff pressed stop.
async fn wait_or_stop(service: &SmsService, interval: Duration) -> bool {
    if service.stop_requested.load(Ordering::SeqCst) {
        return true;
    }
    tokio::select! {
        _ = tokio::time::sleep(interval) => {}
        _ = service.stop_signal.notified() => {}
    }
    service.stop_requested.load(Ordering::SeqCst)
}

async fn send_batch(
    app: &AppHandle,
    gateway: Option<&Gateway>,
    keys: &[String],
    interval: Duration,
) -> Result<()> {
    let service = app.state::<SmsService>();
    // The interval runs from the start of the previous send, so waiting for the phone to
    // confirm a message does not stretch the batch beyond the estimate shown.
    let mut previous_start: Option<Instant> = None;

    for key in keys {
        // A batch can run for hours, so each message is re-checked: the client
        // may have opted out, booked or been deleted since staff pressed Send.
        let current = pending_messages(app)?;
        let Some(message) = current.iter().find(|candidate| &candidate.key == key) else {
            update_progress(app, |progress| progress.done += 1)?;
            continue;
        };

        if let Some(started) = previous_start
            && wait_or_stop(&service, (interval + jitter()).saturating_sub(started.elapsed())).await
        {
            break;
        }
        if service.stop_requested.load(Ordering::SeqCst) {
            break;
        }

        previous_start = Some(Instant::now());
        // Stopped: not recorded, so it is offered again next time.
        if !deliver(app, gateway, message).await? {
            break;
        }
    }
    Ok(())
}

/// Sends one message by its channel, records how it went and counts it in the progress.
/// False when staff stopped sending before it went.
async fn deliver(app: &AppHandle, gateway: Option<&Gateway>, message: &PendingMessage) -> Result<bool> {
    let service = app.state::<SmsService>();
    let sent = if message.channel == CHANNEL_WHATSAPP {
        let stop = whatsapp::Stop { requested: &service.stop_requested, signal: &service.stop_signal };
        let image = match message.custom_id {
            Some(id) if message.has_image => app.state::<Database>().with(|conn| pending::custom_image(conn, id))?,
            _ => None,
        };
        match whatsapp::send(app, &message.phone, &message.text, image.as_ref(), &stop).await? {
            whatsapp::Outcome::Sent => true,
            whatsapp::Outcome::Stopped => return Ok(false),
            _ => false,
        }
    } else {
        let gateway = gateway.ok_or_else(|| AppError::code("sms_not_configured"))?;
        gateway.send(&message.phone, &message.text).await? == gateway::Outcome::Sent
    };
    app.state::<Database>().with(|conn| pending::record(conn, message, sent))?;
    update_progress(app, |progress| {
        progress.done += 1;
        if sent {
            progress.sent += 1;
        } else {
            progress.failed += 1;
        }
    })?;
    Ok(true)
}

/// Sends one message written by hand (from a car's window) in the background, the same way as
/// a list: it is recorded in the history and shows in the progress on the Messages page.
pub async fn send_one(app: &AppHandle, request: pending::OneMessage) -> Result<()> {
    let message = app.state::<Database>().with(|conn| pending::one_message(conn, request))?;
    let gateway = if message.channel == CHANNEL_SMS {
        let gateway = open_gateway(app).await?;
        gateway.check().await?;
        Some(gateway)
    } else {
        whatsapp::ensure_ready(app).await?;
        None
    };
    app.state::<SmsService>().begin(1)?;
    update_progress(app, |_| {})?;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let error = deliver(&app, gateway.as_ref(), &message).await.err();
        let _ = update_progress(&app, |progress| {
            progress.active = false;
            progress.error = error.map(|code| code.as_str().to_string());
        });
    });
    Ok(())
}

pub fn stop_sending(app: &AppHandle) {
    let service = app.state::<SmsService>();
    service.stop_requested.store(true, Ordering::SeqCst);
    service.stop_signal.notify_waiters();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_batch_runs_at_a_time() {
        let directory = tempfile::tempdir().unwrap();
        let service = SmsService::new(directory.path());
        service.begin(3).unwrap();
        assert_eq!(service.begin(1), Err(AppError::code("sms_busy")));
    }

    #[test]
    fn settings_survive_a_restart() {
        let directory = tempfile::tempdir().unwrap();
        let service = SmsService::new(directory.path());
        service
            .store(StoredSettings {
                address: "192.168.1.50".into(),
                username: "sms".into(),
                reminder_days: 90,
                interval_seconds: 45,
                whatsapp_interval_seconds: 90,
            })
            .unwrap();
        let reopened = SmsService::new(directory.path());
        assert_eq!(reopened.stored().unwrap().address, "192.168.1.50");
        assert_eq!(reopened.stored().unwrap().reminder_days, 90);
        assert_eq!(reopened.stored().unwrap().interval_seconds, 45);
        assert_eq!(reopened.stored().unwrap().whatsapp_interval_seconds, 90);
    }
}
