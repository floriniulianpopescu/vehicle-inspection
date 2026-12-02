import { useEffect, useState } from "react";
import { toast } from "sonner";
import { FormError } from "@/components/data/field";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Textarea } from "@/components/ui/textarea";
import { api, errorMessage, type SmsTemplate } from "@/lib/api";
import { fill } from "@/lib/format";
import { useI18n } from "@/lib/i18n";
import { smsSize } from "@/lib/sms";

const SAMPLE_PLATE = "B123ABC";
const SAMPLE_DATE = "01.01.2030";

function TemplateEditor({ template }: { template: SmsTemplate }) {
  const { t } = useI18n();
  const text = t.sms;
  const initial = [template.text, template.variants[0] ?? "", template.variants[1] ?? ""];
  // The main wording, then the two optional variants.
  const [saved, setSaved] = useState(initial);
  const [values, setValues] = useState(initial);
  const [error, setError] = useState<string | null>(null);
  const changed = values.some((value, index) => value.trim() !== saved[index]);
  // SMS is billed by length, so the longest wording counts.
  const size = values
    .filter((value) => value.trim() !== "")
    .map((value) => smsSize(value.replace(/\{plate\}/g, SAMPLE_PLATE).replace(/\{date\}/g, SAMPLE_DATE)))
    .reduce((longest, next) => (next.characters > longest.characters ? next : longest), smsSize(""));

  function change(index: number, value: string) {
    setValues((previous) => previous.map((old, at) => (at === index ? value : old)));
  }

  async function save() {
    setError(null);
    try {
      const trimmed = values.map((value) => value.trim());
      await api.smsSaveTemplate({ kind: template.kind, text: trimmed[0], variants: trimmed.slice(1) });
      setSaved(trimmed);
      setValues(trimmed);
      toast.success(text.templateSaved);
    } catch (failure) {
      setError(errorMessage(t, failure));
    }
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>{text.kinds[template.kind]}</CardTitle>
      </CardHeader>
      <CardContent className="flex flex-col gap-2">
        <Textarea
          aria-label={text.kinds[template.kind]}
          value={values[0]}
          onChange={(event) => change(0, event.target.value)}
        />
        {[1, 2].map((index) => (
          <Textarea
            key={index}
            rows={2}
            aria-label={`${text.kinds[template.kind]} ${fill(text.variant, { number: index + 1 })}`}
            placeholder={fill(text.variantPlaceholder, { number: index + 1 })}
            value={values[index]}
            onChange={(event) => change(index, event.target.value)}
          />
        ))}
        <p className="text-xs text-muted-foreground">{text.variantsHint}</p>
        {template.kind === "inspection" && (
          <p className="text-xs text-muted-foreground">{text.placeholders}</p>
        )}
        {template.kind !== "inspection" && (
          <p className="text-xs text-muted-foreground">{text.placeholdersPlate}</p>
        )}
        <FormError message={error} />
        <div className="flex items-center justify-between gap-4">
          <span className="text-xs text-muted-foreground">
            {/* Only SMS is billed by length; the others go through WhatsApp. */}
            {template.kind === "inspection"
              ? `${text.smsOnly} ${fill(text.size, { characters: size.characters, parts: size.parts })}`
              : text.whatsappOnly}
          </span>
          <Button size="sm" disabled={!changed || values[0].trim() === ""} onClick={save}>
            {t.data.save}
          </Button>
        </div>
      </CardContent>
    </Card>
  );
}

export function TemplatesTab() {
  const { t } = useI18n();
  const [templates, setTemplates] = useState<SmsTemplate[]>([]);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api
      .smsTemplates()
      .then(setTemplates)
      .catch((failure) => setError(errorMessage(t, failure)));
  }, [t]);

  return (
    <div className="flex flex-col gap-4">
      <p className="text-sm text-muted-foreground">{t.sms.diacriticsHint}</p>
      <FormError message={error} />
      <div className="grid gap-4 lg:grid-cols-2">
        {templates.map((template) => (
          <TemplateEditor key={template.kind} template={template} />
        ))}
      </div>
    </div>
  );
}
