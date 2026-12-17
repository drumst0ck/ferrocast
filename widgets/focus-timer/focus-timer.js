'use strict';
const React = require('react');
const { Action, ActionPanel, Color, Icon, LocalStorage, Widget } = require('@raycast/api');

const SESSION_MS = 25 * 60 * 1000;
const ENDS_AT_KEY = 'focus-timer.endsAt';
const DURATION_KEY = 'focus-timer.duration';

function toPositiveNumber(value) {
  const n = typeof value === 'number' ? value : Number(value);
  return Number.isFinite(n) && n > 0 ? n : undefined;
}

function FocusTimer() {
  const [endsAt, setEndsAt] = React.useState(undefined);
  const [duration, setDuration] = React.useState(undefined);
  const [now, setNow] = React.useState(Date.now());
  const [isLoading, setIsLoading] = React.useState(true);

  React.useEffect(() => {
    let cancelled = false;
    Promise.all([LocalStorage.getItem(ENDS_AT_KEY), LocalStorage.getItem(DURATION_KEY)])
      .then(([savedEndsAt, savedDuration]) => {
        if (cancelled) return;
        const ends = toPositiveNumber(savedEndsAt);
        if (ends !== undefined) {
          setEndsAt(ends);
          setDuration(toPositiveNumber(savedDuration) || SESSION_MS);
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

  React.useEffect(() => {
    if (endsAt === undefined) return undefined;
    setNow(Date.now());
    const id = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(id);
  }, [endsAt]);

  const start = React.useCallback(async () => {
    const nextEndsAt = Date.now() + SESSION_MS;
    await Promise.all([
      LocalStorage.setItem(ENDS_AT_KEY, nextEndsAt),
      LocalStorage.setItem(DURATION_KEY, SESSION_MS),
    ]);
    setDuration(SESSION_MS);
    setNow(Date.now());
    setEndsAt(nextEndsAt);
  }, []);

  const reset = React.useCallback(async () => {
    await Promise.all([
      LocalStorage.removeItem(ENDS_AT_KEY),
      LocalStorage.removeItem(DURATION_KEY),
    ]);
    setEndsAt(undefined);
    setDuration(undefined);
  }, []);

  const complete = endsAt !== undefined && endsAt - now <= 0;
  const subtitle =
    endsAt === undefined ? '25-minute Pomodoro session' : complete ? 'Session complete' : 'Deep work in progress';
  const startTitle = endsAt === undefined ? 'Start Session' : complete ? 'Start Again' : 'Restart Session';

  const actionItems = [
    React.createElement(Action, { key: 'start', title: startTitle, icon: Icon.Play, onAction: start }),
  ];
  if (endsAt !== undefined) {
    actionItems.push(
      React.createElement(Action, { key: 'reset', title: 'Reset Session', icon: Icon.Stop, onAction: reset }),
    );
  }

  const children = React.createElement(Widget.EmptyState, {
    title: 'Ready to focus?',
    subtitle: `Start a ${Math.round(SESSION_MS / 60000)}-minute session`,
  });

  return React.createElement(
    Widget.Timer,
    {
      isLoading,
      title: 'Focus',
      subtitle,
      endsAt,
      duration,
      color: Color.Red,
      actions: React.createElement(ActionPanel, null, ...actionItems),
    },
    children,
  );
}

exports.default = FocusTimer;
