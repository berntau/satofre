# Desenvolvimento

## Compilar

Precisa de Rust (rustup): <https://rustup.rs>

```bash
git clone https://github.com/berntau/satofre.git
cd satofre
cargo build --release
# binários em target/release/: satofre (TUI/CLI) e satofre-gui (janelas)
cargo run --bin satofre-gui   # abre a versão gráfica
cargo test --lib              # testes das regras de negócio
```

## Modelo de dados (SQLite)

- `accounts` — nome, tipo (`fiat`/`btc`), moeda
- `categories` — nome
- `transactions` — data, descrição, categoria, conta, **valor inteiro**: centavos para fiat, sats para BTC; `excluded`
- `prices` — data → BTC em BRL
- `market_cache` — último valor de cada dado de mercado (chave, valor, rótulo, fonte, `fetched_at`)
- `assets` — nome, tipo, quantidade, preço, moeda
- `fixed_expenses` — nome, valor, dia, conta, categoria

Dinheiro é sempre inteiro (`i64`) — nunca float.

## Estrutura

O núcleo é uma biblioteca (`src/lib.rs`) usada pelos dois executáveis; as regras de negócio
(validação e gravação de lançamentos, fixas, ativos, preço médio, backup) ficam em
`service.rs`, então TUI, GUI e MCP se comportam igual.

```
src/
  lib.rs           núcleo compartilhado (db, service, report, market, backup, import, mcp)
  service.rs       regras de negócio + testes (cargo test --lib)
  main.rs          satofre: CLI (clap), TUI e despacho de comandos
  bin/satofre-gui/ satofre-gui (egui/eframe): app.rs estado e jobs, dialogs.rs formulários,
                   widgets.rs/theme.rs visual, fmt.rs formatação pt-BR, pages/ uma tela por arquivo
  market.rs        dados de mercado online: provedores com reserva, cache e atualização
  db.rs            schema/migrações, SQLCipher, contas, transações, ativos, fixos, perfis
  import.rs        import/export CSV
  backup.rs        backup .satofre criptografado (Argon2id + XChaCha20-Poly1305)
  splash.rs        animação da moeda de BTC antes de pedir a senha
  report/
    mod.rs         núcleo: patrimônio, preços, ATH, série mensal, snapshots
    analytics.rs   estatísticas, burn rate, fixas vs variáveis, totais mensais, sats
    indicators.rs  indicadores locais do BTC (Mayer, 200W MA, RSI, Pi Cycle, Power Law…)
  mcp/
    mod.rs         servidor HTTP / JSON-RPC e ciclo de vida
    schema.rs      definição das 30 ferramentas
    handlers.rs    execução das ferramentas
  tui/
    mod.rs         App/estado, run, event_loop e helpers de entrada
    key.rs         teclado (abas, listas, formulários, confirmação, busca)
    input.rs       mouse, tela inicial e menu lateral
    actions.rs     salvar formulários
    format.rs      formatação numérica e resumo de perfis
    theme.rs       cores, ícones, logo, bloqueios e widgets base
    ui/
      mod.rs         draw principal e foco
      shell.rs       tela inicial, menu lateral, ajuda e rodapé
      dashboard.rs   aba Resumo
      charts.rs      gráfico de linha do patrimônio
      transactions.rs, fixed.rs, assets.rs, profiles.rs
      reports/       abas de Relatórios (mod.rs + summary.rs)
      forms.rs       modais de formulário
assets/      icon.png e satofre.ico (embutido no .exe via build.rs/winresource)
packaging/   satofre.desktop (Linux)
examples/    exemplo.csv — dados fictícios, formato aceito pelo import
```
