import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { SendIcon } from "lucide-react";
import { toast } from "sonner";
import { FormError } from "@/components/data/field";
import { Button } from "@/components/ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import { api, errorMessage, type Car, type PickerOption, type SendProgress, type SmsTemplate } from "@/lib/api";
import { displayDate } from "@/lib/format";
import { useI18n } from "@/lib/i18n";
import { formatPhone } from "@/lib/romanian";

type Kind = "inspection" | "feedback" | "thanks" | "custom";
const KINDS: Kind[] = ["inspection", "feedback", "thanks", "custom"];
type Channel = "whatsapp" | "sms";

/** One of a text's filled-in wordings at random, with the car's plate and ITP date put in. */
function wordingFor(template: SmsTemplate | undefined, car: Car): string {
  if (!template) return "";
  const wordings = [template.text, ...template.variants].filter((text) => text.trim() !== "");
  const chosen = wordings[Math.floor(Math.random() * wordings.length)] ?? "";
  return chosen
    .replace(/\{plate\}/g, car.plate)
    .replace(/\{date\}/g, car.nextRevision ? displayDate(car.nextRevision) : "-");
}

/**
 * Sends one message about this car to one of its numbers, from the car's window: a saved text
 * (ITP reminder, feedback, thank-you) to adjust, or one written from scratch. It goes like the
 * lists' messages: recorded in the history on the Messages page, its progress shown there too.
 */
export function SendOnePanel({
  car,
  latest,
  onFinished,
}: {
  car: Car;
  latest: PickerOption | null;
  /** After the message went (or failed), to show it in the car's message list. */
  onFinished: () => void;
}) {
  const { t } = useI18n();
  const text = t.sms;
  const [templates, setTemplates] = useState<SmsTemplate[]>([]);
  const [kind, setKind] = useState<Kind | null>(null);
  const [clientId, setClientId] = useState(latest ? String(latest.id) : "");
  const [channel, setChannel] = useState<Channel>("whatsapp");
  const [body, setBody] = useState("");
  const [sending, setSending] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api.smsTemplates().then(setTemplates).catch(() => {});
  }, []);

  // When this message's batch ends, say how it went.
  useEffect(() => {
    if (!sending) return;
    const stop = listen<SendProgress>("sms-progress", (event) => {
      const progress = event.payload;
      if (progress.active) return;
      setSending(false);
      if (progress.error) toast.error(errorMessage(t, progress.error));
      else if (progress.sent > 0) toast.success(text.oneSent);
      else toast.error(text.oneFailed);
      onFinished();
    });
    return () => void stop.then((unlisten) => unlisten());
  }, [sending, t, text, onFinished]);

  function choose(next: Kind) {
    setKind(next);
    setError(null);
    setBody(next === "custom" ? "" : wordingFor(templates.find((template) => template.kind === next), car));
  }

  async function send() {
    if (!kind) return;
    setError(null);
    try {
      await api.smsSendOne({ carId: car.carId, clientId: Number(clientId), kind, channel, text: body });
      setSending(true);
      toast.info(text.oneSending);
    } catch (failure) {
      setError(errorMessage(t, failure));
    }
  }

  return (
    <section className="flex flex-col gap-2 rounded-md border p-3">
      <h3 className="text-sm font-semibold">{text.oneTitle}</h3>
      {car.clients.length === 0 ? (
        <p className="text-sm text-muted-foreground">{text.oneNoNumber}</p>
      ) : (
        <>
          <div role="radiogroup" aria-label={text.type} className="flex flex-wrap gap-1">
            {KINDS.map((value) => (
              <Button
                key={value}
                type="button"
                role="radio"
                aria-checked={kind === value}
                variant={kind === value ? "default" : "outline"}
                size="sm"
                onClick={() => choose(value)}
              >
                {text.kinds[value]}
              </Button>
            ))}
          </div>
          {kind && (
            <>
              <div className="flex flex-wrap items-center gap-2">
                <Select value={clientId} onValueChange={setClientId}>
                  <SelectTrigger className="w-44" aria-label={t.data.phone}>
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    {car.clients.map((client) => (
                      <SelectItem key={client.id} value={String(client.id)}>
                        {formatPhone(client.label)}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
                <div role="radiogroup" aria-label={text.channel} className="flex gap-1">
                  {(["whatsapp", "sms"] as const).map((value) => (
                    <Button
                      key={value}
                      type="button"
                      role="radio"
                      aria-checked={channel === value}
                      variant={channel === value ? "default" : "outline"}
                      size="sm"
                      onClick={() => setChannel(value)}
                    >
                      {text.channels[value]}
                    </Button>
                  ))}
                </div>
              </div>
              <Textarea
                rows={4}
                aria-label={text.message}
                placeholder={text.onePlaceholder}
                value={body}
                onChange={(event) => setBody(event.target.value)}
              />
              <FormError message={error} />
              <div className="flex items-center justify-between gap-2">
                <span className="text-xs text-muted-foreground">{text.oneHint}</span>
                <Button size="sm" disabled={body.trim() === "" || !clientId || sending} onClick={send}>
                  <SendIcon />
                  {sending ? text.oneInProgress : text.oneSend}
                </Button>
              </div>
            </>
          )}
        </>
      )}
    </section>
  );
}
