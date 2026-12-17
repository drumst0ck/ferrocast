import { Action, ActionPanel, Color, Icon, Widget } from "@raycast/api";
import { useCallback, useEffect, useState } from "react";

const API_URL = "https://api.coingecko.com/api/v3/coins/bitcoin/market_chart?vs_currency=usd&days=1";
const COIN_URL = "https://www.coingecko.com/en/coins/bitcoin";

type Point = { time: number; value: number };

function formatUsd(value: number | null): string {
  if (value === null || !Number.isFinite(value)) return "—";
  return `$${value.toLocaleString("en-US", { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
}

function formatPercent(value: number | null): string {
  if (value === null || !Number.isFinite(value)) return "—";
  const sign = value > 0 ? "+" : "";
  return `${sign}${value.toFixed(2)}%`;
}

export default function PriceChart() {
  const [points, setPoints] = useState<Point[]>([]);
  const [price, setPrice] = useState<number | null>(null);
  const [change, setChange] = useState<number | null>(null);
  const [isLoading, setIsLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setIsLoading(true);
    setError(null);
    try {
      const response = await fetch(API_URL, { headers: { Accept: "application/json" } });
      if (!response.ok) throw new Error(`CoinGecko responded with ${response.status}`);
      const data = (await response.json()) as { prices?: [number, number][] };
      const prices = Array.isArray(data && data.prices) ? data.prices : [];
      const mapped: Point[] = [];
      for (const entry of prices) {
        if (!Array.isArray(entry) || entry.length < 2) continue;
        const time = Number(entry[0]);
        const value = Number(entry[1]);
        if (Number.isFinite(time) && Number.isFinite(value)) mapped.push({ time, value });
      }
      mapped.sort((a, b) => a.time - b.time);
      const step = Math.max(1, Math.ceil(mapped.length / 96));
      const sampled =
        mapped.length > 96 ? mapped.filter((_, index) => index % step === 0 || index === mapped.length - 1) : mapped;
      if (sampled.length < 2) throw new Error("CoinGecko returned no price data");
      const first = sampled[0].value;
      const last = sampled[sampled.length - 1].value;
      setPoints(sampled);
      setPrice(last);
      setChange(first > 0 ? ((last - first) / first) * 100 : null);
    } catch (e) {
      setPoints([]);
      setPrice(null);
      setChange(null);
      setError(e instanceof Error ? e.message : "Could not reach CoinGecko");
    } finally {
      setIsLoading(false);
    }
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  const rising = change === null ? true : change >= 0;
  const color = rising ? Color.Green : Color.Red;
  const values = points.map((point) => point.value);
  const low = values.length > 0 ? Math.min(...values) : 0;
  const high = values.length > 0 ? Math.max(...values) : 0;
  const span = high - low || Math.max(Math.abs(high) * 0.01, 1);
  const average = values.length > 0 ? values.reduce((sum, value) => sum + value, 0) / values.length : 0;

  return (
    <Widget.Charts
      isLoading={isLoading}
      actions={
        <ActionPanel>
          <Action.OpenInBrowser title="Open Bitcoin on CoinGecko" url={COIN_URL} />
          <Action title="Reload Chart" icon={Icon.ArrowClockwise} onAction={load} />
        </ActionPanel>
      }
    >
      <Widget.EmptyState
        title={error ? "Couldn't load the chart" : "No price data"}
        subtitle={error ? "Check your connection and reload" : "CoinGecko returned no readings"}
      />
      {points.length >= 2 ? (
        <Widget.Charts.Item
          title="Bitcoin · 24h"
          color={color}
          points={points}
          min={low - span * 0.05}
          max={high + span * 0.05}
          referenceLine={average}
          accessories={[
            { text: { value: formatUsd(price), color: Color.PrimaryText }, tooltip: "Current price" },
            { text: { value: formatPercent(change), color }, tooltip: "24-hour change" },
          ]}
        />
      ) : null}
    </Widget.Charts>
  );
}
