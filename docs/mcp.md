# Servidor MCP

O `satofre` pode expor os dados para uma IA local via **MCP (HTTP JSON-RPC 2.0)**:

Alterações feitas pelo MCP (ou por qualquer comando CLI em outro terminal) são **detectadas
automaticamente** pela TUI aberta em até ~250 ms — ela recarrega e mostra `atualizado
automaticamente` no rodapé, sem precisar teclar `r`.

Pode ser ligado de duas formas:

- **Na TUI:** tecle **`m`** — o topo mostra `MCP ● on :5200` (ou `MCP ○ off (m)`); `m` de novo desliga.
- **Pela CLI:** `satofre --db satofre.db mcp` (escuta só em 127.0.0.1:5200; `--port` muda a porta).

Endpoint: `http://localhost:5200/mcp`

## Pedir ao agente

O botão **✦ Pedir ao agente** (barra lateral da GUI) ou a tecla **`A`** (TUI) liga o MCP, se
preciso, e abre um terminal novo com o [Claude Code](https://claude.com/claude-code) conectado
só ao satofre. O agente consulta contas e categorias, propõe o lançamento e só grava depois que
você confirma. Ferramentas de leitura são liberadas sem perguntar.

- Windows: usa o Claude Code do Windows se houver; senão, o do WSL, pelo Windows Terminal.
- Linux: abre no primeiro terminal encontrado (`x-terminal-emulator`, `gnome-terminal`, `konsole`…). macOS: Terminal.
- O agente roda na pasta `~/.satofre/agente` (na primeira vez o Claude pede para confiar nela).
- Outro terminal ou agente: defina `SATOFRE_AGENT_CMD` (`{port}` vira a porta do MCP).

No Claude Desktop (`%APPDATA%\Claude\claude_desktop_config.json`):

```json
{
  "mcpServers": {
    "satofre": {
      "command": "npx",
      "args": ["mcp-remote", "http://localhost:5200/mcp"]
    }
  }
}
```

**30 ferramentas:** `get_indicators` (indicadores + preço, variações e fonte), `update_market_data` (busca online), `get_accounts`, `get_categories`, `get_transactions` (filtros de data,
conta, categoria, busca), `add_transaction`, `add_transfer`, `delete_transaction`, `set_price`,
`set_fx`, `get_net_worth`, `get_month_summary`, `get_ath`, `get_monthly_totals`,
`get_wealth_series`, `get_burn_rate`, `get_fixed_vs_variable`, `get_statistics`,
`get_sats_metrics`, `set_excluded_category`, `get_fixed_expenses`, `add_fixed_expense`,
`pay_fixed_expense`, `get_assets` (inclui dividendo estimado por dia), `add_asset`,
`update_asset`, `set_asset_dividend`, `get_profiles`, `add_profile`, `add_profile_line`.

- Escuta apenas em `localhost`; se o banco estiver criptografado, pede a senha ao subir.
- `add_transaction`: `amount` negativo = despesa; na moeda da conta (reais para fiat, BTC para bitcoin).
- `add_transfer` cria as duas pernas ligadas (ex.: compra de BTC: BRL → BTC), excluídas por padrão.
