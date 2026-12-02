import { useEffect, useState } from "react";
import { FolderIcon, XIcon } from "lucide-react";
import { FormError } from "@/components/data/field";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { api, errorMessage } from "@/lib/api";
import { useI18n } from "@/lib/i18n";

/** Settings: the folder that holds one folder per car, named by its plate. */
export function CarFolderCard() {
  const { t } = useI18n();
  const text = t.settings.carFolders;
  const [root, setRoot] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api.carFolderRoot().then(setRoot).catch(() => {});
  }, []);

  async function choose() {
    setError(null);
    try {
      const chosen = await api.carFolderChoose();
      if (chosen) setRoot(chosen);
    } catch (failure) {
      setError(errorMessage(t, failure));
    }
  }

  async function clear() {
    setError(null);
    try {
      await api.carFolderClear();
      setRoot(null);
    } catch (failure) {
      setError(errorMessage(t, failure));
    }
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>{text.title}</CardTitle>
      </CardHeader>
      <CardContent className="flex flex-col gap-3">
        <p className="text-sm text-muted-foreground">{text.hint}</p>
        <p className="text-sm break-all">
          <span className="font-medium">{text.current}: </span>
          {root ?? <span className="text-muted-foreground">{text.none}</span>}
        </p>
        <FormError message={error} />
        <div className="flex flex-wrap gap-2">
          <Button variant="outline" onClick={() => void choose()}>
            <FolderIcon />
            {root ? text.change : text.choose}
          </Button>
          {root && (
            <Button variant="ghost" onClick={() => void clear()}>
              <XIcon />
              {text.clear}
            </Button>
          )}
        </div>
      </CardContent>
    </Card>
  );
}
