import { useState } from "react";
import { toast } from "sonner";
import { CarDetailsDialog } from "@/components/data/car-details-dialog";
import { CarDialog } from "@/components/data/car-dialog";
import { api, errorMessage, type Car } from "@/lib/api";
import { useI18n } from "@/lib/i18n";

/**
 * Opens a car's details window, the same one as in Data, from anywhere that knows the car's id
 * (a message row, say). Its Edit button opens the car form; `onChanged` runs after a save.
 */
export function useCarInfo(onChanged?: () => void) {
  const { t } = useI18n();
  const [viewing, setViewing] = useState<Car | null>(null);
  const [editing, setEditing] = useState<Car | null>(null);

  async function open(carId: number | null) {
    if (carId == null) return;
    try {
      const page = await api.listCars({
        search: "",
        frequency: null,
        revisionState: null,
        revisionFrom: null,
        revisionTo: null,
        sort: "plate",
        carId,
        page: 0,
      });
      // A car deleted meanwhile has nothing to show.
      if (page.rows[0]) setViewing(page.rows[0]);
    } catch (failure) {
      toast.error(errorMessage(t, failure));
    }
  }

  const windows = (
    <>
      {viewing && (
        <CarDetailsDialog
          car={viewing}
          onClose={() => setViewing(null)}
          onEdit={() => {
            setEditing(viewing);
            setViewing(null);
          }}
        />
      )}
      {editing && (
        <CarDialog
          car={editing}
          onClose={() => setEditing(null)}
          onSaved={() => {
            setEditing(null);
            onChanged?.();
          }}
        />
      )}
    </>
  );

  return { open, windows };
}
