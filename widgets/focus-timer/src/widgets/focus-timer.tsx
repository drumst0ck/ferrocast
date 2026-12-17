import { Action, ActionPanel, Color, Icon, LocalStorage, Widget } from "@raycast/api";
import { useCallback, useEffect, useState } from "react";

const SESSION_MS = 25 * 60 * 1000;
const ENDS_AT_KEY = "focus-timer.endsAt";
const DURATION_KEY = "focus-timer.duration";

function toPositiveNumber(value: unknown): number | undefined {
  const n = typeof value === "number" ? value : Number(value);
  return Number.isFinite(n) && n > 0 ? n : undefined;
}

export default function FocusTimer() {
  const [endsAt, setEndsAt] = useState<number | undefined>(undefined);
  const [duration, setDuration] = useState<number | undefined>(undefined);
  const [now, setNow] = useState(Date.now());
  const [isLoading, setIsLoading] = useState(true);

  useEffect(() => {
    let cancelled = false;
    Promise.all([LocalStorage.getItem(ENDS_AT_KEY), LocalStorage.getItem(DURATION_KEY)])
      .then(([savedEndsAt, savedDuration]) => {
        if (cancelled) return;
        const ends = toPositiveNumber(savedEndsAt);
        if (ends !== undefined) {
          setEndsAt(ends);
          setDuration(toPositiveNumber(savedDuration) ?? SESSION_MS);
        }
      })
      .catch(() => {})
      .finally(() => {
        if (!cancelled) setIsLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    if (endsAt === undefined) return undefined;
    setNow(Date.now());
    const id = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(id);
  }, [endsAt]);

  const start = useCallback(async () => {
    const nextEndsAt = Date.now() + SESSION_MS;
    await Promise.all([
      LocalStorage.setItem(ENDS_AT_KEY, nextEndsAt),
      LocalStorage.setItem(DURATION_KEY, SESSION_MS),
    ]);
    setDuration(SESSION_MS);
    setNow(Date.now());
    setEndsAt(nextEndsAt);
  }, []);

  const reset = useCallback(async () => {
    await Promise.all([
      LocalStorage.removeItem(ENDS_AT_KEY),
      LocalStorage.removeItem(DURATION_KEY),
    ]);
    setEndsAt(undefined);
    setDuration(undefined);
  }, []);

  const complete = endsAt !== undefined && endsAt - now <= 0;
  const subtitle =
    endsAt === undefined ? "25-minute Pomodoro session" : complete ? "Session complete" : "Deep work in progress";
  const startTitle = endsAt === undefined ? "Start Session" : complete ? "Start Again" : "Restart Session";

  return (
    <Widget.Timer
      isLoading={isLoading}
      title="Focus"
      subtitle={subtitle}
      endsAt={endsAt}
      duration={duration}
      color={Color.Red}
      actions={
        <ActionPanel>
          <Action title={startTitle} icon={Icon.Play} onAction={start} />
          {endsAt !== undefined ? <Action title="Reset Session" icon={Icon.Stop} onAction={reset} /> : null}
        </ActionPanel>
      }
    >
      <Widget.EmptyState title="Ready to focus?" subtitle={`Start a ${Math.round(SESSION_MS / 60000)}-minute session`} />
    </Widget.Timer>
  );
}
