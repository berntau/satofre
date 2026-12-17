<img src="assets/icon.png" width="110" align="right" alt="satofre">

# satofre

**Finanças pessoais em sats.** App local, offline, em Rust, com interface de terminal (TUI).

Cada pessoa roda o seu: os dados ficam num único arquivo SQLite na sua máquina — sem nuvem, sem conta, sem telemetria. Toda despesa é convertida em satoshis pelo preço do BTC na data.

> `sato` (satoshi) + `fre` (cofre).

<p align="center">
  <img src="assets/mascot.jpg" width="380" alt="Mascote do satofre: Satoshi velhinho de boné vermelho e óculos de bitcoin segurando um cofre">
</p>

## Instalar

### Binário pronto (recomendado)

Baixe o arquivo do seu sistema na aba [Releases](../../releases) (ou em **Actions → build → Artifacts**):

| Sistema | Arquivo |
|---|---|
| Windows | `satofre-windows-x64.zip` → `satofre.exe` |
| Linux | `satofre-linux-x64.zip` → `satofre` |
| macOS | `satofre-macos-arm64.zip` → `satofre` |

### Linux: atalho no menu

```bash
cp packaging/satofre.desktop ~/.local/share/applications/
cp assets/icon.png ~/.local/share/icons/satofre.png
```

No Windows: extraia e **dê dois cliques no `satofre.exe`** — ele abre a TUI direto, sem terminal nem comandos. O banco (`satofre.db`) é criado/aberto ao lado do executável, então a pasta inteira é portátil (copie a pasta inteira para backup/mudar de PC).

Para usar os comandos de CLI (importar CSV, lançar por linha de comando), abra o PowerShell ou Windows Terminal na pasta do exe.

### Compilar do código

Precisa de Rust (rustup): <https://rustup.rs>

```bash
git clone https://github.com/berntau/satofre.git
cd satofre
cargo build --release
# binário em target/release/satofre (satofre.exe no Windows)
```

## Começando do zero

```bash
satofre account "Conta Corrente" --currency BRL
satofre account "Carteira BTC" --kind btc
satofre price 2026-01-10 350000              # BTC em BRL na data (opcional, mas necessário pro total em sats)
satofre add 2026-01-05 "Salário" 5000.00 "Conta Corrente" Salário
satofre add 2026-01-07 "Supermercado" -150.00 "Conta Corrente" Alimentação
satofre balance
satofre tui
```

Um arquivo de exemplo no formato aceito está em [`examples/exemplo.csv`](examples/exemplo.csv).

## Importar do Valt

O `satofre` importa o CSV exportado pelo app [Valt](https://github.com/btcdoomguy/valt) (`Exportar Transações`):

```bash
satofre import minhas-transacoes.csv
```

Contas e categorias são criadas automaticamente a partir do arquivo. O export do Valt não tem a flag de lançamentos excluídos, então ela é inferida pelo nome ("Saldo inicial…", "Aporte inicial…", "Consolidação…" etc.). No export do próprio `satofre` essa informação vai numa coluna `excluded`.

## Comandos

| Comando | O que faz |
|---|---|
| `account <nome> [--kind fiat\|btc] [--currency BRL]` | cria uma conta |
| `add <data> <descrição> <valor> <conta> <categoria>` | lança uma transação (valor negativo = despesa) |
| `balance` | saldo por conta + patrimônio em R$ e em sats |
| `price <data> <btc_brl>` | cadastra/atualiza o preço do BTC em BRL numa data |
| `price-import <arquivo.csv>` | importa preços de BTC em lote (`date,btc_brl` por linha) |
| `exclude-category <nome>` | alterna uma categoria na lista de excluídas dos relatórios analíticos |
| `fx <moeda> <brl>` | câmbio para converter ativos em moeda estrangeira (ex.: `satofre fx USD 5.70`) |
| `import <arquivo.csv>` | importa CSV (formato Valt ou satofre) |
| `export <arquivo.csv>` | exporta as transações em CSV |
| `backup <arquivo.satofre>` | backup **criptografado** de tudo (contas, transações, perfis, ativos, preços) |
| `restore <arquivo.satofre>` | restaura um backup (use `--db novo.db` ou `--force`) |
| `encrypt` | criptografa o banco em uso com SQLCipher (pede a senha nova) |
| `rekey` | troca a senha do banco criptografado |
| `decrypt` | remove a senha (volta para texto claro) |
| `mcp [--port 5200]` | sobe o servidor MCP local em `http://127.0.0.1:5200/mcp` |
| `tui` | abre a interface no terminal |

Opção global `--db <arquivo>` para escolher o banco (padrão: `satofre.db` ao lado do executável). Rodar `satofre` sem comando nenhum abre a TUI.

## TUI

Em terminais com pelo menos 110 colunas há um **menu lateral fixo** à esquerda com a marca
`₿ satofre`, as 6 abas (a ativa destacada em laranja), o selo `● oculto`, o indicador do MCP
(`MCP ● on :5200` / `MCP ○ off (m)`) e a versão. Em terminais mais estreitos o menu vira abas
horizontais no topo. O topo da área principal mostra o caminho da aba atual (`› Transações`) e o
rodapé mostra as teclas contextuais, mensagens e `? ajuda`.

**Foco:** com o menu lateral visível, o foco fica no **menu lateral** (borda laranja) ou no
**conteúdo** à direita. `Tab`/`Shift+Tab` alternam o foco; no menu, `↑`/`↓` (`j`/`k`) mudam de aba
e `Enter`/`→`/`l` abrem o conteúdo à direita; no conteúdo, `←`/`h` (ou `Esc`, quando não está em
filtro/perfil) voltam ao menu. `1`–`6` pulam direto para a aba com o foco no conteúdo. O topo
mostra a dica `Tab menu lateral` / `Tab/→ conteúdo` conforme o foco.

| Tecla | Onde | Ação |
|---|---|---|
| `q` / `Ctrl+C` | geral | sair (`Ctrl+C` sai de qualquer tela, inclusive formulários) |
| `?` | geral | ajuda com todos os atalhos (rolável com `j`/`k`/`PgUp`/`PgDn`; fecha com `?` ou `Esc`) |
| `1`–`6` | geral | ir direto para a aba no menu lateral: Resumo · Transações · Fixos · Ativos · Preço Médio · Relatórios (foco vai para o conteúdo) |
| `Tab` / `Shift+Tab` | geral | alternar o foco entre o menu lateral e o conteúdo (sem menu lateral: próxima / anterior aba) |
| `Enter` / `→` / `l` | menu lateral | abrir a aba selecionada à direita (foco no conteúdo) |
| `←` `→` / `h` `l` | conteúdo | `←`/`h` volta ao menu lateral; em Relatórios: página anterior/próxima (na 1ª página `←` volta ao menu); dentro de um perfil: volta aos perfis |
| `↑` `↓` / `j` `k` | menu / listas | no menu lateral muda de aba; nas listas move a seleção |
| `Esc` | geral | volta ao menu lateral (ou limpa filtro / fecha perfil; nunca sai do app) |
| `g` / `G` (`Home` / `End`) | listas | primeiro / último item |
| `PgUp` / `PgDn` | listas, Relatórios | página (em Relatórios: página anterior/próxima) |
| `r` | geral | recarregar do banco |
| `a` | geral | nova transação (despesa, receita ou transferência) |
| `n` | geral | nova conta (fiat ou bitcoin) |
| `e` / `Enter` | Transações | editar o lançamento selecionado |
| `d` | Transações | excluir (com confirmação; transferência apaga as duas pernas) |
| `/` | Transações | buscar por descrição, categoria ou conta |
| `f` | Transações | filtrar por conta (cicla: todas → cada conta) |
| `c` | Transações | filtrar por categoria |
| `x` / `Esc` | Transações | limpar filtros |
| `a` / `e` / `d` | Fixos | nova despesa fixa · editar · excluir |
| `Enter` / `p` | Fixos | lançar o pagamento do mês (abre a transação pré-preenchida) ou desfazer |
| `[` / `]` | Fixos | mês anterior / próximo mês |
| `a` / `e` / `p` / `d` | Ativos | novo ativo · editar · atualizar preço · excluir |
| `a` / `e` / `d` / `Enter` / `→` | Preço Médio | novo perfil · renomear · excluir · abrir perfil (linhas) |
| `a` / `e` / `d` / `Esc` / `←` | Preço Médio (dentro do perfil) | nova linha · editar · excluir · voltar aos perfis |
| `[` / `]` | Relatórios | mês anterior / próximo mês |
| `t` | Relatórios (Evolução) | alterna o período do gráfico (6 / 12 / 24 / 60 meses) |
| `o` | geral | ocultar / mostrar valores (modo privacidade) |
| `m` | geral | ligar / desligar o servidor MCP (indicador `MCP ● on :5200` no menu lateral ou no topo) |
| mouse | geral | clique no menu lateral, nas páginas de Relatórios e nas linhas das listas; roda do mouse rola as listas |

O rodapé mostra as teclas da aba atual à esquerda e a mensagem + `? ajuda` à direita. Na aba
Transações, a barra de filtros exibe a busca, os filtros ativos (`conta: … ×`, `categoria: … ×`)
e a contagem (`7 de 27 transações`). Em Relatórios o topo mostra o caminho
`Relatórios › página` (também clicável).

No formulário de transação: `Tab`/`↓` próximo campo · `←` `→` alterna opções (tipo, conta,
excluído) · `Ctrl+U` limpa o campo · `Enter` salva · `Esc` cancela.

Linhas em cinza na aba Transações são lançamentos **excluídos** (aportes iniciais e transferências
entre carteiras — contam no saldo, não entram em receita/despesa).

### Despesas fixas

Na aba **Fixos** cada despesa tem uma ocorrência por mês (`[`/`]` navega entre os meses):
`○ PENDENTE` até você teclar `Enter`/`p`, que abre a transação já preenchida (dia, valor, conta,
categoria) — ao salvar ela fica **vinculada** (`fixed_expense_id` + `fixed_ref = YYYY-MM`) e a
ocorrência vira `● PAGO`. `Enter` numa ocorrência paga pergunta se quer desfazer. Parcelamentos
terminam desmarcando **Ativa** na edição (o histórico continua).

### Ativos e Preço Médio

**Ativos** (aba 4): cadastre ações, ETFs, cripto etc. com quantidade, preço, moeda e, opcionalmente,
o **dividendo por ação por dia** na moeda do ativo (ex.: SATA = `0.0502` USD/dia). `p` atualiza o
preço rapidamente; o título soma o valor por moeda e o rodapé mostra a **renda estimada**:
`Dividendos estimados R$ 0,97/dia ≈ 372 sats/dia (≈ 11.160 sats/mês)` — calculada com o câmbio
(`fx`) e o último preço do BTC.

**Preço Médio** (aba 5): crie um perfil (ex.: `Bitcoin`) e cadastre as linhas — Compra, Venda ou
Posição inicial — com data, quantidade em sats e valor em R$. O perfil calcula sozinho (regra da
média ponderada): sats, custo total, preço médio em R$/BTC e o resultado contra o último preço
cadastrado em `satofre price`.

### Relatórios (aba 6)

Cinco páginas navegáveis com `←`/`→` (`h`/`l`), `PgUp`/`PgDn` ou clique no topo
(`Relatórios › página`). Tudo calculado localmente a partir das transações, preços e snapshots:

- **Resumo**: patrimônio hoje (R$, sats e USD), contas/BTC/ativos, máxima histórica (ATH) com
  maior drawdown, dias submerso e preço do BTC para voltar ao ATH, stack máximo com % do supply,
  mês selecionado (`[`/`]`) com receitas/despesas/sobra/BTC/resultado/stack, estatísticas
  (mediana de despesas 12m + YoY, mediana em sats, cobertura), despesas por categoria e
  **gráfico de evolução de 12 meses** com eixos, escala em R$, variação % e tabela dos últimos
  6 meses
- **Mensal**: patrimônio, % vs mês anterior e vs ano anterior, receitas, despesas, BTC
  comprado/vendido/renda/despesas nos últimos 12 meses
- **Categorias**: despesas e receitas por categoria, burn rate (gastou até agora, média diária,
  projeção de fechamento, mediana 12m) e fixas vs variáveis
- **Sats**: ganhos e gastos em sats por mês (fiat convertido pelo preço da data), compras,
  vendas e stack velocity
- **Evolução**: gráfico de linha com eixos e rótulos para 6/12/24/60 meses (`t` troca o
  período; `[`/`]` ancora o mês final), meses sem dado viram lacunas em vez de interpolar, e
  resumo de mín/máx/variação/média do período

## Modelo de dados (SQLite)

- `accounts` — nome, tipo (`fiat`/`btc`), moeda
- `categories` — nome
- `transactions` — data, descrição, categoria, conta, **valor inteiro**: centavos para fiat, sats para BTC; `excluded`
- `prices` — data → BTC em BRL
- `assets` — nome, tipo, quantidade, preço, moeda
- `fixed_expenses` — nome, valor, dia, conta, categoria

Dinheiro é sempre inteiro (`i64`) — nunca float.

## Backup criptografado (levar para outro PC)

```bash
satofre --db satofre.db backup meu-backup.satofre      # pede a senha (com confirmação)
satofre --db novo.db restore meu-backup.satofre         # restaura/abre em outro PC
```

O arquivo `.satofre` contém **todas** as tabelas (contas, categorias, transações, preços,
câmbios, ativos, despesas fixas, perfis de preço médio) em JSON, cifrado com
**XChaCha20-Poly1305** e chave derivada da senha por **Argon2id** (19 MiB, 2 iterações).
Formato: `SATOFRE1` + versão + salt (16) + nonce (24) + ciphertext.

- Sem a senha o backup é irrecuperável — guarde-a bem.
- Para restaurar sobre um banco que já tem dados, use `--force` (ele substitui tudo).
- Em scripts: `--password <senha>` evita o prompt (cuidado: fica no histórico do shell).
- O `satofre.db` local continua em texto claro; use o backup `.satofre` para transportar
  com segurança entre máquinas (criptografia em repouso do banco local está no roadmap).

## Modo privacidade

Tecle **`o`** em qualquer aba: o **patrimônio total** (no Resumo e em Relatórios → "Patrimônio
hoje") vira `••••••` e aparece um selo `● oculto` no topo. No gráfico de evolução, os valores do
eixo e da tabela de meses também são ocultados. Os demais valores (saldos por conta, lançamentos,
categorias) continuam visíveis. Tecle `o` de novo para mostrar.

## Servidor MCP

O `satofre` pode expor os dados para uma IA local via **MCP (HTTP JSON-RPC 2.0)**:

Alterações feitas pelo MCP (ou por qualquer comando CLI em outro terminal) são **detectadas
automaticamente** pela TUI aberta em até ~250 ms — ela recarrega e mostra `atualizado
automaticamente` no rodapé, sem precisar teclar `r`.

Pode ser ligado de duas formas:

- **Na TUI:** tecle **`m`** — o topo mostra `MCP ● on :5200` (ou `MCP ○ off (m)`); `m` de novo desliga.
- **Pela CLI:** `satofre --db satofre.db mcp` (escuta só em 127.0.0.1:5200; `--port` muda a porta).

Endpoint: `http://localhost:5200/mcp`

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

**28 ferramentas:** `get_accounts`, `get_categories`, `get_transactions` (filtros de data,
conta, categoria, busca), `add_transaction`, `add_transfer`, `delete_transaction`, `set_price`,
`set_fx`, `get_net_worth`, `get_month_summary`, `get_ath`, `get_monthly_totals`,
`get_wealth_series`, `get_burn_rate`, `get_fixed_vs_variable`, `get_statistics`,
`get_sats_metrics`, `set_excluded_category`, `get_fixed_expenses`, `add_fixed_expense`,
`pay_fixed_expense`, `get_assets` (inclui dividendo estimado por dia), `add_asset`,
`update_asset`, `set_asset_dividend`, `get_profiles`, `add_profile`, `add_profile_line`.

- Escuta apenas em `localhost`; se o banco estiver criptografado, pede a senha ao subir.
- `add_transaction`: `amount` negativo = despesa; na moeda da conta (reais para fiat, BTC para bitcoin).
- `add_transfer` cria as duas pernas ligadas (ex.: compra de BTC: BRL → BTC), excluídas por padrão.

## Banco criptografado com senha (SQLCipher)

O `satofre.db` pode ficar cifrado em repouso com **SQLCipher** (AES-256-CBC + HMAC-SHA512,
PBKDF2-HMAC-SHA512 256.000 iterações):

```bash
satofre --db satofre.db encrypt      # pede a senha nova 2x; guarda o original em .pre-encrypt.bak
satofre --db satofre.db              # a partir daí pergunta a senha ao abrir (TUI ou CLI)
satofre --db satofre.db rekey        # troca a senha
satofre --db satofre.db decrypt      # volta para texto claro
```

- Ao abrir a TUI de um banco criptografado, uma **moeda de BTC carrega lentamente** na tela
  (~2 s; qualquer tecla pula) antes de pedir a senha.
- Em scripts/automação: `--db-password <senha>` ou variável `SATOFRE_PASSWORD` (evite deixar
  a senha no histórico do shell).
- Apague o `.pre-encrypt.bak` (cópia em texto claro) depois de confirmar que a senha funciona.
- Senha perdida = banco ilegível (não há recuperação).
- O backup `.satofre` continua funcionando normalmente sobre um banco criptografado.

## Privacidade

- 100% local e offline; sem rede, sem telemetria.
- Seus dados são o arquivo `satofre.db` — faça `satofre backup` com regularidade.

## Roadmap

- [x] Fase 0 — schema, import do CSV do Valt, saldos, TUI somente-leitura
- [x] Fase 1 — CRUD pela TUI (despesa/receita/transferência), contas, categorias, filtros e busca
- [ ] Fase 2 — relatórios (totais do mês, por categoria, patrimônio, ATH, stack máximo)
- [x] Fase 3 — Ativos e Preço Médio (perfis com compras/vendas em sats e resultado)
- [x] Fase 4 — Relatórios (patrimônio, máxima histórica, stack máximo, mês, categorias, evolução)
- [x] Backup criptografado (`.satofre`, Argon2id + XChaCha20-Poly1305) com export/restore
- [x] Banco local criptografado com SQLCipher (`encrypt` / `rekey` / `decrypt`)
- [x] Servidor MCP local (HTTP JSON-RPC) e modo privacidade (`o` oculta os valores)
- [ ] Cotação automática do BTC (opcional, desligável)

## Roadmap da aba Relatórios

- [x] **R0 — base** (feito): patrimônio hoje, máxima histórica, stack máximo, resumo do mês
  (receitas/despesas/sobra, fluxo BTC, resultado total, stack no mês), despesas por categoria,
  evolução mensal e modo privacidade (`o`).
- [x] **R1 — fundamentos**: *snapshots* diários de patrimônio (`wealth_snapshots`, com backfill
  para datas que têm preço) e `price-import` para preços em lote.
- [x] **R2 — resumo, ATH e stack completos**: patrimônio em R$/sats/USD + ativos; ATH com maior
  drawdown, dias submerso e preço do BTC para voltar ao ATH; stack com % do supply e ranking;
  estatísticas (mediana de despesas 12m + YoY, mediana em sats, cobertura em meses).
- [x] **R3 — fluxo do mês**: página *Mensal* (patrimônio, % vs mês/ano anterior, receitas,
  despesas, BTC comprado/vendido/renda/despesas); *Burn rate* e *Fixas vs variáveis*.
- [x] **R4 — sats e categorias**: página *Sats* (ganhos, gastos, compras, vendas, stack
  velocity); *Categorias* com despesas e receitas; `exclude-category` / `set_excluded_category`.
- [x] **R5 — gráficos e navegação**: Relatórios em 5 páginas com breadcrumb clicável
  (`←`/`→`, `h`/`l`, `PgUp`/`PgDn`), gráfico de linha da *Evolução* com eixos/rótulos e
  períodos 6/12/24/60 meses; ajuda `?`, rodapé contextual, mouse (abas, páginas, linhas, roda)
  e busca com contagem/filtros visíveis; 7 ferramentas MCP novas de relatórios (28 no total).
  Falta: Simulated Prices.
- [ ] **R6 — opcional**: indicadores macro (Mayer, Rainbow, Fear & Greed, dominância, 200W MA,
  RSI, Pi Cycle, Power Law, drawdown, Puell) e relatórios de empréstimos/alavancagem.

## Estrutura

```
src/         código (main, db, import, tui)
assets/      icon.png e satofre.ico (embutido no .exe via build.rs/winresource)
packaging/   satofre.desktop (Linux)
examples/    exemplo.csv — dados fictícios, formato aceito pelo import
```

## Licença

MIT — veja [LICENSE](LICENSE).
