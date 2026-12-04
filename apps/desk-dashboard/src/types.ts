// Typed shapes for the local desk API (read-only surface).

export interface HealthDto {
  status: string;
  runtime_mode: string;
  exchange_adapter: string;
  agent_orchestration: string;
  order_execution: string;
  exchange_credentials: string;
}

export interface ModeDto {
  mode: string;
  simulated_execution_permitted: boolean;
  live_trading: string;
}

export interface PortfolioDto {
  cash: string;
  equity: string;
  realized_net_pnl: string;
  open_positions: number;
  paused: boolean;
  killed: boolean;
}

export interface PositionDto {
  candidate_id: string;
  instrument_symbol: string;
  quantity: string;
  mark_price: string;
  average_entry_price: string | null;
  stop_price: string;
  target_price: string;
  pending_exit: boolean;
}

export interface OrderDto {
  order_id: string;
  candidate_id: string;
  instrument_symbol: string;
  side: string;
  order_type: string;
  status: string;
  requested_quantity: string;
  filled_quantity: string;
  limit_price: string | null;
  stop_price: string | null;
  target_price: string | null;
  expires_at_ms: number | null;
  exit_reason: string | null;
}

export interface FillDto {
  fill_id: string;
  order_id: string;
  candidate_id: string;
  instrument_symbol: string;
  side: string;
  quantity: string;
  price: string;
  fee: string;
  filled_at_ms: number;
  exit_reason: string | null;
}

export interface RiskStatusDto {
  paused: boolean;
  killed: boolean;
  max_trade_risk_bps: number;
  max_open_risk_bps: number;
  daily_loss_limit_bps: number;
  max_single_asset_notional_bps: number;
  max_positions: number;
  minimum_notional: string;
  max_spread_bps: number;
}