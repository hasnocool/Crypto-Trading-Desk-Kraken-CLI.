import { useCallback, useEffect, useState } from "react";
import type {
  FillDto,
  HealthDto,
  ModeDto,
  OrderDto,
  PortfolioDto,
  PositionDto,
  RiskStatusDto,
} from "./types";

const API_BASE = "";
const REFRESH_MS = 5_000;

interface DeskSnapshot {
  health: HealthDto | null;
  mode: ModeDto | null;
  portfolio: PortfolioDto | null;
  positions: PositionDto[];
  orders: OrderDto[];
  fills: FillDto[];
  risk: RiskStatusDto | null;
}

const EMPTY: DeskSnapshot = {
  health: null,
  mode: null,
  portfolio: null,
  positions: [],
  orders: [],
  fills: [],
  risk: null,
};

async function fetchJson<T>(path: string): Promise<T> {
  const response = await fetch(`${API_BASE}${path}`, {
    headers: { accept: "application/json" },
  });
  if (!response.ok) {
    throw new Error(`${path} responded ${response.status}`);
  }
  return (await response.json()) as T;
}

async function loadSnapshot(): Promise<DeskSnapshot> {
  const [health, mode, portfolio, positions, orders, fills, risk] = await Promise.all([
    fetchJson<HealthDto>("/api/health"),
    fetchJson<ModeDto>("/api/mode"),
    fetchJson<PortfolioDto>("/api/portfolio"),
    fetchJson<PositionDto[]>("/api/positions"),
    fetchJson<OrderDto[]>("/api/orders"),
    fetchJson<FillDto[]>("/api/fills"),
    fetchJson<RiskStatusDto>("/api/risk"),
  ]);
  return { health, mode, portfolio, positions, orders, fills, risk };
}

function Panel({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="panel">
      <h2>{title}</h2>
      {children}
    </section>
  );
}

function Table({
  columns,
  rows,
}: {
  columns: string[];
  rows: (string | number | boolean | null)[][];
}) {
  if (rows.length === 0) {
    return <p className="empty">No records.</p>;
  }
  return (
    <table>
      <thead>
        <tr>
          {columns.map((column) => (
            <th key={column}>{column}</th>
          ))}
        </tr>
      </thead>
      <tbody>
        {rows.map((row, index) => (
          <tr key={index}>
            {row.map((cell, cellIndex) => (
              <td key={cellIndex}>{cell === null ? "—" : String(cell)}</td>
            ))}
          </tr>
        ))}
      </tbody>
    </table>
  );
}

export function App() {
  const [snapshot, setSnapshot] = useState<DeskSnapshot>(EMPTY);
  const [error, setError] = useState<string | null>(null);
  const [updatedAt, setUpdatedAt] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      setSnapshot(await loadSnapshot());
      setError(null);
      setUpdatedAt(new Date().toLocaleTimeString());
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    }
  }, []);

  useEffect(() => {
    void refresh();
    const timer = window.setInterval(() => void refresh(), REFRESH_MS);
    return () => window.clearInterval(timer);
  }, [refresh]);

  const { portfolio, mode, risk, health } = snapshot;

  return (
    <main>
      <header>
        <h1>Kraken AI Trading Desk</h1>
        <p className="subtitle">
          Local read-only dashboard · paper simulation only · no live trading
        </p>
        <p className="status">
          {error ? <span className="error">API unavailable: {error}</span> : null}
          {updatedAt ? <span>updated {updatedAt}</span> : null}
        </p>
      </header>

      {mode ? (
        <Panel title="Runtime mode">
          <p>
            <strong>{mode.mode}</strong> · simulated execution permitted:{" "}
            {String(mode.simulated_execution_permitted)} · {mode.live_trading}
          </p>
        </Panel>
      ) : null}

      {health ? (
        <Panel title="System health">
          <Table
            columns={["check", "value"]}
            rows={[
              ["status", health.status],
              ["runtime mode", health.runtime_mode],
              ["exchange adapter", health.exchange_adapter],
              ["agent orchestration", health.agent_orchestration],
              ["order execution", health.order_execution],
              ["exchange credentials", health.exchange_credentials],
            ]}
          />
        </Panel>
      ) : null}

      {portfolio ? (
        <Panel title="Paper portfolio (simulated)">
          <Table
            columns={["cash", "equity", "realized net P&L", "open positions", "paused", "killed"]}
            rows={[
              [
                portfolio.cash,
                portfolio.equity,
                portfolio.realized_net_pnl,
                portfolio.open_positions,
                portfolio.paused,
                portfolio.killed,
              ],
            ]}
          />
        </Panel>
      ) : null}

      <Panel title="Positions">
        <Table
          columns={[
            "candidate",
            "instrument",
            "quantity",
            "mark",
            "avg entry",
            "stop",
            "target",
            "exit pending",
          ]}
          rows={snapshot.positions.map((position) => [
            position.candidate_id,
            position.instrument_symbol,
            position.quantity,
            position.mark_price,
            position.average_entry_price,
            position.stop_price,
            position.target_price,
            position.pending_exit,
          ])}
        />
      </Panel>

      <Panel title="Orders">
        <Table
          columns={[
            "order",
            "candidate",
            "instrument",
            "side",
            "type",
            "status",
            "requested",
            "filled",
            "limit",
            "expires",
            "exit reason",
          ]}
          rows={snapshot.orders.map((order) => [
            order.order_id,
            order.candidate_id,
            order.instrument_symbol,
            order.side,
            order.order_type,
            order.status,
            order.requested_quantity,
            order.filled_quantity,
            order.limit_price,
            order.expires_at_ms,
            order.exit_reason,
          ])}
        />
      </Panel>

      <Panel title="Fills">
        <Table
          columns={[
            "fill",
            "order",
            "instrument",
            "side",
            "quantity",
            "price",
            "fee",
            "at (ms)",
            "exit reason",
          ]}
          rows={snapshot.fills.map((fill) => [
            fill.fill_id,
            fill.order_id,
            fill.instrument_symbol,
            fill.side,
            fill.quantity,
            fill.price,
            fill.fee,
            fill.filled_at_ms,
            fill.exit_reason,
          ])}
        />
      </Panel>

      {risk ? (
        <Panel title="Risk status">
          <Table
            columns={[
              "paused",
              "killed",
              "max trade bps",
              "max open bps",
              "daily loss bps",
              "max asset bps",
              "max positions",
              "min notional",
              "max spread bps",
            ]}
            rows={[
              [
                risk.paused,
                risk.killed,
                risk.max_trade_risk_bps,
                risk.max_open_risk_bps,
                risk.daily_loss_limit_bps,
                risk.max_single_asset_notional_bps,
                risk.max_positions,
                risk.minimum_notional,
                risk.max_spread_bps,
              ],
            ]}
          />
        </Panel>
      ) : null}

      <footer>
        <p>
          All values are simulated local paper state. Simulated performance is
          never realized money.
        </p>
      </footer>
    </main>
  );
}