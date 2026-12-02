import { useEffect, useState, type FormEvent } from "react";
import { AutocompleteInput } from "@/components/autocomplete-input";
import { EntityPicker, isNewOption } from "@/components/data/entity-picker";
import { Field, FormError, FormWarning } from "@/components/data/field";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { api, errorMessage, type Car, type Frequency, type PickerOption } from "@/lib/api";
import { suggestManufacturers, suggestModels } from "@/lib/car-models";
import { compactPlate, formatPhone, plateProblems, type PlateProblem } from "@/lib/romanian";
import { displayDate, fill, parseDate, todayIso } from "@/lib/format";
import { useI18n } from "@/lib/i18n";

export const FREQUENCIES: Frequency[] = [6, 12, 24, 36];

const UNKNOWN = "unknown";
/** Typed in Last inspection when there is no valid one, e.g. the car failed its ITP. */
const NO_DATE = "-";

/** Empty or "-" means no last inspection: the car is saved with an unknown state. */
function hasNoDate(text: string): boolean {
  const trimmed = text.trim();
  return trimmed === "" || trimmed === NO_DATE;
}

/**
 * The last inspection date saved in this session. A new car starts with it, or with today
 * when the app has just started.
 */
let rememberedRevision: string | null = null;

/** Existing cars whose plate starts with what is typed, for filling in the new car form. */
function useMatchingCars(plate: string, enabled: boolean): Car[] {
  const [cars, setCars] = useState<Car[]>([]);
  const prefix = compactPlate(plate);
  useEffect(() => {
    if (!enabled || prefix.length < 2) {
      setCars([]);
      return;
    }
    let stale = false;
    api
      .listCars({
        search: "",
        frequency: null,
        revisionState: null,
        revisionFrom: null,
        revisionTo: null,
        sort: "plate",
        platePrefix: prefix,
        page: 0,
      })
      .then((page) => {
        if (!stale) setCars(page.rows.slice(0, 8));
      })
      .catch(() => {
        if (!stale) setCars([]);
      });
    return () => {
      stale = true;
    };
  }, [prefix, enabled]);
  return cars;
}

/**
 * The car's most recent number: whoever brought it to its last inspection, otherwise the
 * newest client linked to it.
 */
export function latestClient(car: Car): PickerOption | null {
  const brought = car.clients.find((client) => client.id === car.inspectedBy);
  if (brought) return brought;
  return car.clients.reduce<PickerOption | null>(
    (newest, client) => (newest === null || client.id > newest.id ? client : newest),
    null,
  );
}

export function CarDialog({
  car,
  onClose,
  onSaved,
  onOpenExisting,
  pickedFromPlate = false,
  initialPlate = "",
  onBackToNew,
}: {
  car: Car | null;
  onClose: () => void;
  onSaved: (car: PickerOption) => void;
  /** A car picked from the plate suggestions of the new car form, to edit instead. */
  onOpenExisting?: (car: Car) => void;
  /** `car` was picked from the plate suggestions of the new car form. */
  pickedFromPlate?: boolean;
  /** The plate to start a new car with. */
  initialPlate?: string;
  /**
   * The plate of a car picked from the suggestions was changed: start a new car with this plate
   * instead, leaving the picked car as it was.
   */
  onBackToNew?: (plate: string) => void;
}) {
  const { t } = useI18n();
  const [plate, setPlate] = useState(car?.plate ?? initialPlate);
  const [manufacturer, setManufacturer] = useState(car?.manufacturer ?? "");
  const [model, setModel] = useState(car?.model ?? "");
  // Editing a car usually means it came in for a new inspection, so the date starts at today.
  // Nothing is stored until Save; "keep" puts the saved date back.
  const savedRevision = car?.lastRevision ? displayDate(car.lastRevision) : "";
  const [lastRevision, setLastRevision] = useState(() =>
    displayDate(car ? todayIso() : (rememberedRevision ?? todayIso())),
  );
  const [frequency, setFrequency] = useState<Frequency | null>(car?.revisionFrequency ?? null);
  // Only the most recent number is shown; the car's other numbers stay linked when saving and
  // are listed in its details window.
  const latest = car ? latestClient(car) : null;
  const [clients, setClients] = useState<PickerOption[]>(latest ? [latest] : []);
  const kept = (car?.clients ?? []).filter((client) => client.id !== latest?.id);
  const [notes, setNotes] = useState(car?.notes ?? "");
  const [feedback, setFeedback] = useState(car?.feedback ?? false);
  // The plate warning waits until the field is left, so it does not flash while typing.
  const [typingPlate, setTypingPlate] = useState(false);
  // Plates are suggested in the new car form, and still after one was picked from there, so
  // another can be chosen; a car opened with Edit keeps a plain plate field.
  const suggestsPlates = Boolean(onOpenExisting) && (!car || pickedFromPlate);
  const matching = useMatchingCars(plate, suggestsPlates).filter((match) => match.carId !== car?.carId);

  function plateMessage(problem: PlateProblem): string {
    const text = t.data.plateProblems;
    if (problem.kind === "county") return fill(text.county, { county: problem.county });
    if (problem.kind === "digits") {
      return problem.county === "B" ? text.digitsBucharest : fill(text.digits, { county: problem.county });
    }
    return problem.kind === "letters" ? text.letters : text.format;
  }

  function changePlate(value: string) {
    // Changing the plate of a picked car means another car: start a new one with this plate.
    if (car && pickedFromPlate && onBackToNew && compactPlate(value) !== compactPlate(car.plate)) {
      onBackToNew(value);
      return;
    }
    setPlate(value);
  }
  // Who brought the car on its saved date; a car inspected by someone unrecorded keeps
  // "unknown" on that date.
  const savedInspectedBy =
    car?.inspectedBy != null ? String(car.inspectedBy) : car?.lastRevision ? UNKNOWN : "";
  // A new date is a new visit, so who came is asked again (one linked client is chosen by itself).
  const [inspectedBy, setInspectedBy] = useState(
    car?.lastRevision === todayIso() ? savedInspectedBy : "",
  );
  const [error, setError] = useState<string | null>(null);

  // Only a linked client can have brought the car. With one client there is nothing to choose.
  const chosenIsLinked = clients.some((client) => String(client.id) === inspectedBy);
  const broughtBy =
    inspectedBy === UNKNOWN || chosenIsLinked
      ? inspectedBy
      : clients.length === 0
        ? UNKNOWN
        : clients.length === 1
          ? String(clients[0].id)
          : "";

  function changeLastRevision(value: string) {
    setLastRevision(value);
    // A different date is a different visit, so ask again who came; the saved date brings back
    // who came then.
    setInspectedBy(car?.lastRevision && parseDate(value) === car.lastRevision ? savedInspectedBy : "");
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    const revision = hasNoDate(lastRevision) ? null : parseDate(lastRevision);
    if (!hasNoDate(lastRevision) && !revision) {
      setError(t.data.errors.invalid_date);
      return;
    }
    if (!frequency) {
      setError(t.data.errors.required_fields);
      return;
    }
    if (revision && !broughtBy) {
      setError(t.data.chooseClient);
      return;
    }
    const bringer = clients.find((client) => String(client.id) === broughtBy);
    try {
      const saved = await api.saveCar({
        carId: car?.carId ?? null,
        plate,
        manufacturer,
        model,
        lastRevision: revision,
        revisionFrequency: frequency,
        notes,
        feedback,
        clientIds: [
          ...clients.filter((client) => !isNewOption(client)).map((client) => client.id),
          ...kept.filter((client) => !clients.some((chosen) => chosen.id === client.id)).map((client) => client.id),
        ],
        newPhones: clients.filter(isNewOption).map((client) => client.label),
        inspectedBy: revision && bringer && !isNewOption(bringer) ? bringer.id : null,
        inspectedByPhone: revision && bringer && isNewOption(bringer) ? bringer.label : null,
      });
      if (revision) rememberedRevision = revision;
      onSaved(saved);
    } catch (failure) {
      setError(errorMessage(t, failure));
    }
  }

  return (
    <Dialog open onOpenChange={onClose}>
      <DialogContent className="max-h-[90vh] overflow-y-auto">
        <DialogHeader>
          <DialogTitle>{car ? t.data.editCar : t.data.newCar}</DialogTitle>
        </DialogHeader>
        <form onSubmit={submit} className="flex flex-col gap-4">
          <Field label={t.data.plate}>
            {/* Above the field, once it is left: what does not fit the Romanian format. */}
            {!typingPlate &&
              plateProblems(plate).map((problem) => (
                <FormWarning key={problem.kind} message={plateMessage(problem)} />
              ))}
            {!suggestsPlates || !onOpenExisting ? (
              <Input
                value={plate}
                onChange={(event) => setPlate(event.target.value)}
                onFocus={() => setTypingPlate(true)}
                onBlur={() => setTypingPlate(false)}
                required
                autoFocus
              />
            ) : (
              <AutocompleteInput
                value={plate}
                onChange={changePlate}
                required
                autoFocus
                pickOnTab={false}
                onFocus={(event) => {
                  setTypingPlate(true);
                  // Typing goes on at the end of a plate carried over from the picked car.
                  const end = event.currentTarget.value.length;
                  event.currentTarget.setSelectionRange(end, end);
                }}
                onBlurCapture={() => setTypingPlate(false)}
                suggestions={matching.map((match) => ({
                  key: String(match.carId),
                  label: match.plate,
                  hint: [match.manufacturer, match.model === "-" ? "" : match.model].join(" ").trim(),
                }))}
                onPick={(suggestion) => {
                  const match = matching.find((item) => String(item.carId) === suggestion.key);
                  if (match) onOpenExisting(match);
                }}
              />
            )}
            {suggestsPlates && matching.length > 0 && (
              <span className="text-xs font-normal text-muted-foreground">{t.data.plateSuggestHint}</span>
            )}
            {car && pickedFromPlate && (
              <span className="text-xs font-normal text-muted-foreground">{t.data.pickedCarHint}</span>
            )}
          </Field>
          <div className="grid grid-cols-2 gap-4">
            <Field label={t.data.model}>
              <AutocompleteInput
                value={model}
                placeholder={t.data.modelOptional}
                onChange={setModel}
                suggestions={suggestModels(model, manufacturer).map((item) => ({
                  key: `${item.manufacturer}|${item.model}`,
                  label: item.model,
                  hint: item.manufacturer,
                }))}
                onPick={(suggestion) => {
                  const [brand, name] = suggestion.key.split("|");
                  setModel(name);
                  setManufacturer(brand);
                }}
              />
            </Field>
            <Field label={t.data.manufacturer}>
              <AutocompleteInput
                value={manufacturer}
                onChange={setManufacturer}
                suggestions={suggestManufacturers(manufacturer).map((name) => ({ key: name, label: name }))}
                onPick={(suggestion) => setManufacturer(suggestion.key)}
                required
              />
            </Field>
          </div>
          <EntityPicker
            kind="client"
            label={t.data.linkedClients}
            selected={clients}
            onChange={setClients}
            multiple
            allowNewPhone
            compact
            linkedTo={car?.carId ?? null}
          />
          {kept.length > 0 && (
            <p className="-mt-2 text-xs text-muted-foreground">
              {fill(t.data.otherNumbersKept, { count: kept.length })}
            </p>
          )}
          <div className="grid grid-cols-2 gap-4">
            <Field label={t.data.lastRevision}>
              <Input
                value={lastRevision}
                placeholder={`${t.data.dateFormat} / ${NO_DATE}`}
                onChange={(event) => changeLastRevision(event.target.value)}
              />
              {/* Always shown, so the form never shifts while typing. */}
              <span className="text-xs font-normal text-muted-foreground">{t.data.noDateHint}</span>
              {car && lastRevision.trim() !== savedRevision && (
                <span className="flex flex-wrap items-center gap-x-1 text-xs font-normal text-muted-foreground">
                  {fill(t.data.savedRevision, { date: savedRevision || "-" })}
                  <button
                    type="button"
                    className="text-primary underline underline-offset-2"
                    onClick={() => {
                      setLastRevision(savedRevision);
                      setInspectedBy(savedInspectedBy);
                    }}
                  >
                    {t.data.keepSavedRevision}
                  </button>
                </span>
              )}
            </Field>
            <div role="radiogroup" aria-label={t.data.frequency} className="flex flex-col gap-1.5">
              <span className="text-sm leading-none font-medium">{t.data.frequency}</span>
              <div className="grid grid-cols-4 gap-1">
                {FREQUENCIES.map((months) => (
                  <Button
                    key={months}
                    type="button"
                    role="radio"
                    aria-checked={frequency === months}
                    variant={frequency === months ? "default" : "outline"}
                    onClick={() => setFrequency(months)}
                  >
                    {t.data.monthsShort[months]}
                  </Button>
                ))}
              </div>
            </div>
          </div>
          {!hasNoDate(lastRevision) && (
            <Field label={t.data.inspectedBy}>
              <Select value={broughtBy} onValueChange={setInspectedBy}>
                <SelectTrigger className="w-full">
                  <SelectValue placeholder={t.data.chooseClient} />
                </SelectTrigger>
                <SelectContent>
                  {clients.map((client) => (
                    <SelectItem key={client.id} value={String(client.id)}>
                      {formatPhone(client.label)}
                    </SelectItem>
                  ))}
                  <SelectItem value={UNKNOWN}>{t.data.unknownClient}</SelectItem>
                </SelectContent>
              </Select>
              <p className="text-xs font-normal text-muted-foreground">{t.data.inspectedByHint}</p>
            </Field>
          )}
          <Field label={t.data.notes}>
            <Textarea
              value={notes}
              rows={2}
              placeholder={t.data.modelOptional}
              onChange={(event) => setNotes(event.target.value)}
            />
          </Field>
          <label className="flex items-start gap-2 text-sm">
            <Checkbox
              className="mt-0.5"
              checked={feedback}
              onCheckedChange={(checked) => setFeedback(checked === true)}
            />
            <span className="flex flex-col gap-0.5">
              <span className="font-medium">{t.data.feedback}</span>
              <span className="text-xs text-muted-foreground">{t.data.feedbackHint}</span>
            </span>
          </label>
          <FormError message={error} />
          <DialogFooter>
            <Button type="button" variant="outline" onClick={onClose}>
              {t.data.cancel}
            </Button>
            <Button type="submit">{t.data.save}</Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
