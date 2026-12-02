import { useEffect, useState } from "react";
import { Trash2Icon } from "lucide-react";
import { toast } from "sonner";
import { FormError } from "@/components/data/field";
import { useMessageFilters } from "@/components/sms/message-filters";
import { useCarInfo } from "@/components/data/car-info";
import { EmptyRow, Pager } from "@/components/data/table-parts";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { api, errorMessage, type HistoryFilter, type Page, type SentMessage } from "@/lib/api";
import { displayDate, displayDateTime, fill } from "@/lib/format";
import { formatPhone } from "@/lib/romanian";
import { useI18n } from "@/lib/i18n";

type StatusFilter = "all" | "sent" | "failed";
const STATUS_FILTERS: StatusFilter[] = ["all", "sent", "failed"];

/**
 * The messages sent through one channel, newest first. Failed ones can be deleted, one at a time
 * or all those shown; sent ones stay.
 */
export function HistoryTab({
  channel,
  onDeleted,
}: {
  channel: "sms" | "whatsapp";
  /** After failed messages were deleted, so the lists to send show them as not sent again. */
  onDeleted?: () => void;
}) {
  const { t } = useI18n();
  const text = t.sms;
  const [page, setPage] = useState(0);
  const [list, setList] = useState<Page<SentMessage>>({ rows: [], total: 0 });
  const [error, setError] = useState<string | null>(null);
  const [statusFilter, setStatusFilter] = useState<StatusFilter>("all");
  const filters = useMessageFilters(text.sentAt);
  const { search, from, to } = filters;
  const [reloaded, setReloaded] = useState(0);
  const [confirmAll, setConfirmAll] = useState(false);
  // Clicking a row shows the car, as in Data.
  const carInfo = useCarInfo(() => setReloaded((value) => value + 1));
  const filter: HistoryFilter = {
    channel,
    status: statusFilter === "all" ? null : statusFilter,
    search,
    from,
    to,
  };

  async function removeFailed(ids: number[]) {
    setError(null);
    try {
      const deleted = await api.smsDeleteFailed(ids, filter);
      toast.success(fill(text.failedDeleted, { count: deleted }));
      setConfirmAll(false);
      setReloaded((value) => value + 1);
      onDeleted?.();
    } catch (failure) {
      setError(errorMessage(t, failure));
    }
  }

  // A new search or period starts again from the first page.
  useEffect(() => setPage(0), [filters.key]);

  useEffect(() => {
    let current = true;
    api
      .smsHistory(page, filter)
      .then((next) => {
        if (current) setList(next);
      })
      .catch((failure) => current && setError(errorMessage(t, failure)));
    return () => {
      current = false;
    };
    // filter is rebuilt every render from the values listed here.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [page, channel, statusFilter, search, from, to, t, reloaded]);

  return (
    <div className="flex flex-col gap-3">
      <FormError message={error} />
      {filters.bar}
      <div role="radiogroup" aria-label={text.status} className="flex flex-wrap gap-1">
        {STATUS_FILTERS.map((value) => (
          <Button
            key={value}
            role="radio"
            aria-checked={statusFilter === value}
            variant={statusFilter === value ? "default" : "outline"}
            size="sm"
            onClick={() => {
              setStatusFilter(value);
              setPage(0);
            }}
          >
            {text.statusFilters[value]}
          </Button>
        ))}
        {statusFilter === "failed" && list.total > 0 && (
          <Button variant="outline" size="sm" className="ml-auto" onClick={() => setConfirmAll(true)}>
            <Trash2Icon />
            {fill(text.deleteFailedAll, { count: list.total })}
          </Button>
        )}
      </div>
      <Table>
        <TableHeader>
          <TableRow>
            <TableHead>{text.sentAt}</TableHead>
            <TableHead>{text.type}</TableHead>
            <TableHead>{t.data.phone}</TableHead>
            <TableHead>{t.data.plate}</TableHead>
            <TableHead>{text.carName}</TableHead>
            <TableHead>{text.status}</TableHead>
            <TableHead>{text.message}</TableHead>
            <TableHead className="w-10" />
          </TableRow>
        </TableHeader>
        <TableBody>
          {list.rows.length === 0 && <EmptyRow columns={8} />}
          {list.rows.map((message) => (
            <TableRow
              key={message.messageId}
              // Compact rows: little padding, the message cut to two lines.
              className={`[&>td]:py-1 ${message.carId != null ? "cursor-pointer" : ""}`}
              title={message.carId != null ? text.openCar : undefined}
              onClick={() => void carInfo.open(message.carId)}
            >
              <TableCell>{displayDateTime(message.sentAt)}</TableCell>
              <TableCell>
                <Badge variant="secondary">
                  {message.kind === "custom" && message.customName ? message.customName : text.kinds[message.kind]}
                </Badge>
              </TableCell>
              <TableCell className="whitespace-nowrap">{formatPhone(message.phone)}</TableCell>
              {/* Blue: the car came for its ITP after this reminder was sent. */}
              <TableCell className={`font-medium ${message.cameOn ? "text-blue-700 dark:text-blue-300" : ""}`}>
                {message.plate ?? "-"}
              </TableCell>
              <TableCell>{message.carName || "-"}</TableCell>
              <TableCell>
                <span className="flex flex-col items-start text-[11px] leading-tight">
                  <Badge variant={message.status === "sent" ? "outline" : "destructive"}>
                    {text.statuses[message.status]}
                  </Badge>
                  {message.cameOn && (
                    <span className="font-medium text-emerald-700 dark:text-emerald-300">
                      {fill(text.cameOn, { date: displayDate(message.cameOn) })}
                    </span>
                  )}
                </span>
              </TableCell>
              <TableCell className="min-w-64 whitespace-normal">
                {/* At most two lines; hovering shows all of it. */}
                <span className="line-clamp-2" title={message.text}>
                  {message.text}
                </span>
              </TableCell>
              <TableCell onClick={(event) => event.stopPropagation()}>
                {message.status === "failed" && (
                  <Button
                    variant="ghost"
                    size="icon"
                    title={text.deleteFailed}
                    aria-label={`${text.deleteFailed} ${formatPhone(message.phone)}`}
                    onClick={() => void removeFailed([message.messageId])}
                  >
                    <Trash2Icon />
                  </Button>
                )}
              </TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
      <Pager page={page} total={list.total} onPage={setPage} />
      {carInfo.windows}

      {confirmAll && (
        <Dialog open onOpenChange={() => setConfirmAll(false)}>
          <DialogContent>
            <DialogHeader>
              <DialogTitle>{fill(text.deleteFailedAll, { count: list.total })}</DialogTitle>
              <DialogDescription>{text.deleteFailedConfirm}</DialogDescription>
            </DialogHeader>
            <DialogFooter>
              <Button variant="outline" onClick={() => setConfirmAll(false)}>
                {t.data.cancel}
              </Button>
              <Button variant="destructive" onClick={() => void removeFailed([])}>
                <Trash2Icon />
                {t.data.delete}
              </Button>
            </DialogFooter>
          </DialogContent>
        </Dialog>
      )}
    </div>
  );
}
