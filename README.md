<img src="assets/icon.png" width="110" align="right" alt="satofre">

# satofre

**Finanças pessoais em sats.** App local, em Rust, com **duas interfaces sobre o mesmo banco**: janelas e botões (`satofre-gui`) e terminal (`satofre`, TUI).

Cada pessoa roda o seu: os dados ficam num único arquivo SQLite na sua máquina — sem nuvem, sem conta, sem telemetria. A única rede usada é a busca de cotações públicas do BTC (desligável com `--offline`). Toda despesa é convertida em satoshis pelo preço do BTC na data.

> `sato` (satoshi) + `fre` (cofre).

<p align="center">
  <img src="assets/mascot.jpg" width="380" alt="Mascote do satofre: Satoshi velhinho de boné vermelho e óculos de bitcoin segurando um cofre">
</p>

## Instalar

### Binário pronto (recomendado)

Baixe o arquivo do seu sistema na aba [Releases](../../releases) (ou em **Actions → build → Artifacts**):

| Sistema | Arquivo | Janelas e botões | Terminal (TUI/CLI) |
|---|---|---|---|
| Windows | `satofre-windows-x64.zip` | `satofre-gui.exe` | `satofre.exe` |
| Linux | `satofre-linux-x64.zip` | `satofre-gui` | `satofre` |
| macOS | `satofre-macos-arm64.zip` | `satofre-gui` | `satofre` |

Os dois programas usam o **mesmo `satofre.db`** (ao lado do executável) e podem ficar abertos
ao mesmo tempo: o que você lança em um aparece no outro em menos de um segundo.

### Linux: atalho no menu

```bash
cp packaging/satofre.desktop ~/.local/share/applications/
cp assets/icon.png ~/.local/share/icons/satofre.png
```

No Windows: extraia e **dê dois cliques no `satofre-gui.exe`** (janelas e botões) ou no `satofre.exe` (TUI no terminal). O banco (`satofre.db`) é criado/aberto ao lado do executável, então a pasta inteira é portátil (copie a pasta inteira para backup/mudar de PC).

Para usar os comandos de CLI (importar CSV, lançar por linha de comando), abra o PowerShell ou Windows Terminal na pasta do exe.

### Compilar do código

Precisa de Rust (rustup): <https://rustup.rs>

```bash
git clone https://github.com/berntau/satofre.git
cd satofre
cargo build --release
# binários em target/release/: satofre (TUI/CLI) e satofre-gui (janelas)
cargo run --bin satofre-gui   # abre a versão gráfica
cargo test --lib              # testes das regras de negócio
```

## Versão gráfica (satofre-gui)

<p align="center">
  <img src="assets/screenshots/gui-inicio.png" width="49%" alt="Tela Início da versão gráfica">
  <img src="assets/screenshots/gui-indicadores.png" width="49%" alt="Relatórios › Indicadores na versão gráfica">
</p>
<p align="center">
  <img src="assets/screenshots/gui-transacoes.png" width="49%" alt="Transações na versão gráfica">
  <img src="assets/screenshots/gui-fluxo.png" width="49%" alt="Relatórios › Fluxo na versão gráfica">
</p>

<sub>Capturas com dados fictícios.</sub>

Tudo o que a TUI faz, com mouse, formulários e gráficos interativos (zoom com a roda, valor ao
passar o mouse):

- **Início**: patrimônio total, bitcoin (sats e % do patrimônio), contas, ativos; botões rápidos
  *Despesa*, *Receita*, *Transferência / comprar BTC* e *+ Conta*; resumo do mês (receitas,
  despesas, sobra, despesas em sats, fixas pendentes, leitura do mercado) e últimas transações.
- **Transações**: busca, filtros por conta, categoria, tipo e mês, totais do filtro e tabela com
  editar/excluir (duplo clique edita). Transferências (⇄) e pagamentos de fixas (↻) marcados.
- **Despesas fixas**: total do mês, pago e falta pagar; *Pagar* abre o lançamento já preenchido
  (dá para ajustar o valor do mês, ex.: promoção); menu ⋯ com desfazer, editar e excluir.
- **Ativos**: valor do portfólio em R$ e sats, renda estimada por dia/mês e card por ativo.
- **Preço médio**: perfis com posição, custo, preço médio e resultado; operações por ano e resumo mensal.
- **Relatórios**: Resumo (patrimônio, ATH, stack, taxa de queima, estatísticas, mercado,
  preços simulados), Patrimônio (linha R$ e sats, 6m–5a), Fluxo (barras receitas × despesas,
  fixas × variáveis, totais mensais), Sats (ganhos × gastos + velocidade), Categorias (barras) e
  **Indicadores** — *leitura geral* (“8 de 9 indicadores: zona barata”), nomes em português com
  explicação, escala colorida (azul = barato, cinza = neutro, amarelo/rosa = caro — cores
  diferentes do verde/vermelho de ganho/perda) e gráfico do preço com médias de 200 dias e 200 semanas.
- **Configurações**: banco em uso e criptografia, exportar/importar backup `.satofre` (com seletor
  de arquivo), importar/exportar CSV, modo offline, fontes e idade dos dados de mercado, ligar o
  MCP e copiar a configuração do Claude Desktop.
- Topo fixo com cotação BTC/BRL, BTC/USD e USD/BRL, botão *atualizar* e **ocultar valores**
  (modo privacidade). Banco com senha abre numa tela de desbloqueio.
- Opções: `satofre-gui --db arquivo.db --offline`; senha também por `SATOFRE_PASSWORD`.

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
| `market` | busca online o preço do BTC, o histórico diário BTC/BRL, o câmbio USD e os indicadores de mercado |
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

Opção global `--db <arquivo>` para escolher o banco (padrão: `satofre.db` ao lado do executável); `--offline` (ou `SATOFRE_OFFLINE=1`) desliga a busca de mercado da TUI. Rodar `satofre` sem comando nenhum abre a TUI.

## TUI

Em terminais com pelo menos 110 colunas há um **menu lateral fixo** à esquerda com a marca
`₿ satofre`, as 6 abas (a ativa destacada em laranja), o selo `● oculto`, o indicador do MCP
(`MCP ● on :5200` / `MCP ○ off (m)`) e a versão. Em terminais mais estreitos o menu vira abas
horizontais no topo. O topo da área principal mostra o título da página (`▌ ▦ TRANSAÇÕES`) e, à
direita, uma faixa de cotações com `BTC/BRL` + variação do último preço cadastrado, `USD/BRL`
(câmbio `fx`) e `BTC/USD` (quando há espaço). O rodapé mostra as teclas contextuais, mensagens e
`? ajuda`.

**Tela inicial (dashboard):** ao abrir a TUI aparece um dashboard no estilo LazyVim: logotipo
grande `SATOFRE` em blocos, legenda `finanças pessoais em sats`, menu com ícones e atalhos à
direita (`1`–`6` abas, `b` exportar backup, `i` importar backup, `?` ajuda, `q` sair) e uma
linha de status (`↯ satofre v… · N transações · MCP …`). Navegue com `↑`/`↓` (`j`/`k`), abra com `Enter`/`→`/`l` (ou direto por `1`–`6`), use o
mouse clique/roda e volte para ela a qualquer momento com **`0`**. O item `0 Início` também fica
no topo do menu lateral. Os ícones são símbolos Unicode universais (`⌂ ▦ ⇄ ↻ ◈ ₿ ◔ ? ✕ ↯`), sem
depender de fonte Nerd Font.

A hierarquia visual separa navegação de conteúdo: a aba atual fica em destaque laranja no menu,
o título da página aparece em maiúsculas com barra laranja no topo (`▌ ◔ RELATÓRIOS`) quando o
foco está no conteúdo, e os títulos dos painéis ficam em cinza sem negrito.

**Foco:** com o menu lateral visível, o foco fica no **menu lateral** (borda laranja) ou no
**conteúdo** à direita. `Tab`/`Shift+Tab` alternam o foco; no menu, `↑`/`↓` (`j`/`k`) mudam de aba
e `Enter`/`→`/`l` abrem o conteúdo à direita; no conteúdo, `←`/`h` (ou `Esc`, quando não está em
filtro/perfil) voltam ao menu. `1`–`6` pulam direto para a aba com o foco no conteúdo. O topo
mostra a dica `Tab menu lateral` / `Tab/→ conteúdo` conforme o foco.

| Tecla | Onde | Ação |
|---|---|---|
| `q` / `Ctrl+C` | geral | sair (`Ctrl+C` sai de qualquer tela, inclusive formulários) |
| `?` | geral | ajuda com todos os atalhos (rolável com `j`/`k`/`PgUp`/`PgDn`; fecha com `?` ou `Esc`) |
| `0` | geral | voltar para a tela inicial (dashboard) |
| `1`–`6` | geral | ir direto para a aba no menu lateral: Resumo · Transações · Fixos · Ativos · Preço Médio · Relatórios (foco vai para o conteúdo) |
| `↑` `↓` / `j` `k` + `Enter` / `→` | tela inicial | escolher item do menu e abrir (ou usar o número/atalho mostrado à direita) |
| `Tab` / `Shift+Tab` | geral | alternar o foco entre o menu lateral e o conteúdo (sem menu lateral: próxima / anterior aba) |
| `Enter` / `→` / `l` | menu lateral | abrir a aba selecionada à direita (foco no conteúdo) |
| `←` `→` / `h` `l` | conteúdo | `←`/`h` volta ao menu lateral; em Relatórios: página anterior/próxima (na 1ª página `←` volta ao menu); dentro de um perfil: volta aos perfis |
| `↑` `↓` / `j` `k` | menu / listas | no menu lateral muda de aba; nas listas move a seleção |
| `Esc` | geral | volta ao menu lateral (ou limpa filtro / fecha perfil; nunca sai do app) |
| `g` / `G` (`Home` / `End`) | listas | primeiro / último item |
| `PgUp` / `PgDn` | listas, Relatórios | página (em Relatórios: página anterior/próxima) |
| `r` | geral | recarregar do banco |
| `b` | geral | exportar backup criptografado (`.satofre`) — para copiar ao pendrive |
| `i` | geral | importar backup (`.satofre`) de outro PC/pendrive (substitui os dados, com confirmação) |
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

**Ativos** (aba 4): tela em **grade de cards** por tipo (Ação, ETF, Cripto, Commodity, Outro, cada
um com cor própria): cada card mostra Qtd, Preço, Valor, Div./dia e `✓ incluído no patrimônio` (ou
`⚠ sem câmbio` quando falta a taxa `fx`). À direita ficam os painéis **Resumo do portfólio**
(total de ativos, incluídos no patrimônio, valor total em R$, valor em sats, totais por moeda) e
**Renda estimada** (dividendos em R$/dia, R$/mês, sats/dia e sats/mês calculados com o câmbio `fx`
e o último preço do BTC). `a` novo ativo · `e` editar · `p` atualizar preço · `d` excluir ·
`↑↓`/`j k` percorre os cards (grade rola com muitos ativos).

**Preço Médio** (aba 5): crie um perfil (ex.: `Bitcoin`) e cadastre as linhas — Compra, Venda ou
Posição inicial — com data, quantidade em sats e valor em R$. Dentro do perfil (Enter/→):
- barra com nome do perfil e **ano** (`[`/`]` troca o ano; a tabela e o resumo mensal seguem o ano);
- tabela de operações: Data, Tipo, Qtd (sats), Preço/BTC, Valor e Comentário, com linha de detalhe
  da operação selecionada mostrando Qtd total, Custo total, Custo médio e preço unitário exato;
- **Resumo mensal** do ano (Jan–Dez + Total, colunas Compras e Vendas);
- card **Posição atual**: sats atuais, custo total, preço médio em R$/BTC, preço atual, valor
  atual, % de resultado e resultado em R$ contra o último preço cadastrado em `satofre price`.
`a` nova linha · `e` editar · `d` excluir · `Esc`/`←` volta aos perfis.

### Relatórios (aba 6)

Seis abas navegáveis com `←`/`→` (`h`/`l`), `PgUp`/`PgDn` ou clique no topo:
**Resumo · Patrimônio · Fluxo · Sats · Categorias · Indicadores**. O mês de referência é trocado
com `[` / `]`. Tudo calculado localmente a partir de transações, preços e snapshots:

- **Resumo**: grade de cards no estilo painel — *Patrimônio* (total em BTC/sats, R$, USD, BTC,
  preço do BTC, contas, ativos, % em BTC), *Sua máxima histórica* (ATH, data, diferença atual,
  maior queda e data, dias submerso, preço BTC p/ ATH), *Seu stack* (atual, % do supply, ranking,
  máximo/data/queda), *Estatísticas* (mediana de despesas 12m, mediana em sats, cobertura, YoY),
  *Taxa de queima* (gasto até agora, média diária, projeção, mediana 12m, vs mediana), *Preços
  simulados* (50%, 75%, 150%, 200% do preço atual) e *Indicadores* (resumo dos indicadores locais).
  Em terminais baixos a grade compacta mostra os 6 cards principais.
- **Patrimônio**: gráfico de linha com eixos e rótulos para 6/12/24/60 meses (`t` troca o
  período; `[`/`]` ancora o mês final), meses sem dado viram lacunas em vez de interpolar, e
  resumo de mín/máx/variação/média do período
- **Fluxo**: cards de *Taxa de queima* e *Fixas vs variáveis* do mês + tabela *Totais mensais*
  dos últimos 12 meses (patrimônio, % vs mês/ano anterior, receitas, despesas, BTC comprado,
  vendido, renda e despesas em BTC)
- **Sats**: ganhos e gastos em sats por mês (fiat convertido pelo preço da data), compras,
  vendas e stack velocity
- **Categorias**: despesas e receitas por categoria no mês selecionado
- **Indicadores**: painel de mercado do BTC no mesmo modelo do Valt:
  - faixa **Mercado BTC**: preço em R$ e US$, USD/BRL, variação 24h/7d/30d/1a, fonte e
    "atualizado há X" (selo *DESATUALIZADO* após 24h);
  - lista com os 10 indicadores, cada um com **escala colorida** (verde = barato,
    cinza = neutro, laranja/vermelho = caro) e marcador `●` na posição atual, leitura e fonte;
  - **gráfico do preço BTC/BRL** com média de 200 dias e média de 200 semanas
    (`t` alterna 90 dias · 1 ano · 2 anos · 4 anos · tudo);
  - painel de **detalhe** do indicador selecionado (`↑`/`↓`): regra, faixas e fonte.

  Online (cache em `market_cache`): **Mayer Multiple** e **Rainbow Chart** (charts.bitcoin.com),
  **Medo & Ganância** (alternative.me) e **Dominância BTC** (CoinGecko). Locais, sobre a série
  diária de preços: 200W MA Multiple, RSI mensal 14M (Wilder), Pi Cycle Top, Power Law, BTC ATH
  Drawdown e Puell Multiple. Sem rede, o Mayer cai para o cálculo local (em BRL).

### Dados de mercado (online, automático)

Assim como o Valt, a TUI atualiza o mercado sozinha **ao abrir e a cada 15 minutos**, numa
thread em segundo plano (a tela não trava); `u` na aba Relatórios força a atualização e
`satofre market` / a tool MCP `update_market_data` fazem o mesmo. Cada dado tem fonte principal
e reserva:

| Dado | Fonte | Reserva |
|---|---|---|
| Preço ao vivo BTC/BRL e BTC/USD | Coinbase (spot) | CoinGecko |
| Histórico diário BTC/BRL (desde 2020) | Binance (klines 1d) | CoinGecko (365 dias) |
| Câmbio USD→BRL | Frankfurter (BCE) | currency-api (jsDelivr) → BTC/BRL ÷ BTC/USD |
| Mayer Multiple, Rainbow Chart | charts.bitcoin.com | cálculo local (Mayer) |
| Medo & Ganância | alternative.me | — |
| Dominância BTC | CoinGecko `/global` | — |

- Só GETs em APIs públicas, sem chave e sem enviar nenhum dado seu.
- A primeira busca baixa o histórico inteiro (~2.250 dias); as seguintes só os dias novos.
- Preços cadastrados à mão para datas passadas **não são sobrescritos**; o dia de hoje recebe o
  preço ao vivo. O câmbio `fx USD` é atualizado junto.
- Snapshots de patrimônio só são criados a partir do primeiro lançamento (o histórico de preços
  não gera patrimônio zerado antes disso).
- `--offline` / `SATOFRE_OFFLINE=1` desliga a busca automática.

## Modelo de dados (SQLite)

- `accounts` — nome, tipo (`fiat`/`btc`), moeda
- `categories` — nome
- `transactions` — data, descrição, categoria, conta, **valor inteiro**: centavos para fiat, sats para BTC; `excluded`
- `prices` — data → BTC em BRL
- `market_cache` — último valor de cada dado de mercado (chave, valor, rótulo, fonte, `fetched_at`)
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

**Pela TUI (pendrive → outro PC):**
1. No PC de origem tecle **`b`** (ou `Início › Exportar backup`): o formulário sugere um arquivo
   `satofre-backup-DD-MM-AAAA.satofre` ao lado do banco; troque o caminho para o pendrive
   (ex.: `E:\satofre-backup.satofre`), digite e confirme a senha e tecle `Enter`. Copie o arquivo
   para o pendrive.
2. No outro PC abra o `satofre.exe` (banco novo/vazio), tecle **`i`** (ou
   `Início › Importar backup`), informe o arquivo do pendrive e a senha. Se o banco atual já
   tiver dados, ele pede confirmação (`s`) antes de substituir tudo; depois recarrega e abre o
   Resumo com os dados importados.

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
- **Senha incorreta** não fecha o programa: mostra `✗ Senha incorreta. Tente novamente` e pede a
  senha de novo (Ctrl+C para sair). Se ocorrer outro erro ao abrir a TUI (ex.: `--db-password`
  errado), a janela fica aberta mostrando o erro até pressionar Enter.
- Em scripts/automação: `--db-password <senha>` ou variável `SATOFRE_PASSWORD` (evite deixar
  a senha no histórico do shell).
- Apague o `.pre-encrypt.bak` (cópia em texto claro) depois de confirmar que a senha funciona.
- Senha perdida = banco ilegível (não há recuperação).
- O backup `.satofre` continua funcionando normalmente sobre um banco criptografado.

## Privacidade

- Dados 100% locais; sem telemetria. A rede só é usada para baixar cotações públicas (Coinbase, Binance, Frankfurter, bitcoin.com, alternative.me, CoinGecko) — nada é enviado. Use `--offline` para desligar.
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
- [x] Cotação automática do BTC (opcional, desligável com `--offline`)

## Roadmap da aba Relatórios

### Feito (R0–R5)

- [x] **R0 — base**: patrimônio hoje, máxima histórica, stack máximo, resumo do mês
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
- [x] **R5 — gráficos e navegação**: Relatórios em páginas com breadcrumb clicável
  (`←`/`→`, `h`/`l`, `PgUp`/`PgDn`), gráfico de linha da *Evolução* com eixos/rótulos e
  períodos 6/12/24/60 meses; ajuda `?`, rodapé contextual, mouse (abas, páginas, linhas, roda)
  e busca com contagem/filtros visíveis; 7 ferramentas MCP novas de relatórios (28 no total).

### Próximas fases — Relatórios em abas + indicadores

A partir da R6 a aba Relatórios é reorganizada em **abas internas** (barra de abas no topo,
clicável e navegável por teclado) para separar o que hoje fica espalhado. Cada aba reúne um
assunto e o *Resumo* vira uma grade de cards com os números principais e atalho para o detalhe.

Estrutura alvo das abas:

| Aba | Conteúdo |
|---|---|
| **Resumo** | Cards: Patrimônio, ATH, Stack, Estatísticas, Burn rate, Indicadores, Preços simulados (e Empréstimos/Alavancagem se existirem) |
| **Patrimônio** | Wealth Overview: período diário/semanal/mensal/anual, janela 12/18/24 pontos, séries Total/Fiat/BTC, ativos incluídos |
| **Fluxo** | Monthly Totals completo + gráfico, Burn rate, Fixas vs variáveis (colunas empilhadas), filtro de categorias dos analytics |
| **Sats** | Sats ganhos & gastos (colunas empilhadas) + Stack velocity + tabela de apoio |
| **Categorias** | Despesas e receitas por categoria com filtros de período/contas/categorias e gráficos de barras |
| **Indicadores** | Mayer Multiple, Rainbow, Fear & Greed, Dominância BTC, 200W MA, RSI 14M, Pi Cycle Top, Power Law, BTC ATH Drawdown, Puell Multiple — com faixa, explicação e frescor do dado |

- [ ] **R6 — Relatórios em abas (reorganização)**
  - Trocar a barra atual de páginas por **abas nomeadas** (Resumo · Patrimônio · Fluxo · Sats ·
    Categorias · Indicadores), com clique, `←`/`→`/`h`/`l`, `PgUp`/`PgDn`, breadcrumb e ajuda `?`
    contextual por aba.
  - **Tirar informação solta**: Burn rate e Fixas vs variáveis saem de *Categorias* e vão para
    *Fluxo*; *Evolução* vira *Patrimônio*; *Mensal* vira *Fluxo*; *Resumo* vira grade de cards
    (2 colunas, responsiva) com números-chave e atalho para a aba detalhada.
  - Cards do *Resumo*: Patrimônio (R$/sats/USD, contas/BTC/ativos, proporção em BTC), ATH
    (valor/data, diferença atual, maior drawdown/data, dias submerso, preço BTC p/ ATH), Stack
    (atual, % supply, ranking, máximo/data/queda), Estatísticas (mediana 12m + YoY, mediana em
    sats + YoY em sats, cobertura em meses), Burn rate e Indicadores (estado "sem dados" quando
    faltar base).
  - Estados vazios com orientação, privacidade `o` mascarando patrimônio em todas as abas e
    testes de renderização/navegação (incluindo terminais estreitos).

- [ ] **R7 — Patrimônio (Wealth Overview)**
  - Período **diário/semanal/mensal/anual** e janela **12/18/24** elementos; série de
    **Patrimônio total** (fiat + ativos), **Fiat** e **BTC/sats** (eixo duplo ou gráficos
    separados), com legenda, valores do ponto selecionado e nota "* inclui ativos pelo último
    snapshot disponível".
  - Para o gráfico diário: *snapshots* diários retroativos (replay das transações com preços
    cadastrados) e/ou importação de preços diários; dias/meses sem dado viram lacunas, sem
    interpolar.
  - Aceitar CSV de preços diários (`date,btc_brl` e opcional `btc_usd`) via `price-import` e
    documentar o formato.

- [ ] **R8 — Fluxo mensal completo**
  - Tabela *Mensal* completa: Data, variação % BTC mês/ano, Ativos, Patrimônio total, variação %
    fiat mês/ano, Total receitas/despesas, Receitas/Despesas (fiat), BTC comprado/vendido/renda/
    despesas; seletor **Ano / Todos**; gráfico abaixo da tabela.
  - **Burn rate** em painel próprio: gasto até agora, média diária, projeção de fechamento
    (a partir do dia 5), mediana 12m, vs mediana e aviso de projeção indisponível antes do dia 5.
  - **Fixas vs variáveis** em gráfico de colunas empilhadas mês a mês (fixo × variável), com
    seletor de período e aviso quando não há despesa fixa cadastrada.
  - **Filtro de categorias dos analytics** configurável pela TUI (modal com categorias
    excluídas e salvar/carregar padrão) aplicado a burn rate, fixas vs variáveis e estatísticas
    (hoje só existe via CLI/MCP).

- [ ] **R9 — Sats e Categorias avançadas**
  - Aba *Sats*: gráfico de **colunas empilhadas** "Sats ganhos & gastos" por mês (ganhos em
    verde, gastos em vermelho; fiat convertido pelo preço da data) e gráfico de **Stack
    velocity** (ganhos − gastos + compras − vendas), com tabela de apoio e eixo em sats.
  - Aba *Categorias*: período **Mês / Ano / Todos**; filtros de contas e categorias
    (incluir/excluir) com padrão salvo; gráficos de barras de despesas e receitas por categoria
    (top N + outras) e tabela; suporte a categorias hierárquicas "Pai › Filho" se aplicável.
  - MCP: ferramentas para os relatórios de fluxo, categorias e sats.

- [x] **R10 — Indicadores locais (offline)**
  - Nova aba **Indicadores** em formato de cards/linhas com valor, **faixa interpretativa**,
    explicação das regras e data de referência — sem depender de rede.
  - Calculados a partir de uma **série diária de preços do BTC** (`date,btc_brl,btc_usd`):
    - **Mayer Multiple**: preço ÷ SMA(200 dias) — >2,4 sobrevalorizado · ~1,0 valor justo ·
      <0,8 oportunidade.
    - **200W MA Multiple**: preço ÷ SMA(1400 dias) — ≤1,1x acumulação · 1,1–2,5x meio de ciclo ·
      >2,5x estendido.
    - **RSI mensal (14M, Wilder)**: ≤45 sobrevendido · 45–75 neutro · ≥75 sobrecomprado.
    - **Pi Cycle Top**: SMA(111d) ÷ (2 × SMA(350d)) — <0,70 longe do topo · 0,70–0,90
      aquecendo · ≥1,00 sinal de topo.
    - **Power Law**: log10(preço) = −17,01593313 + 5,84509376 × log10(dias desde 2009-01-03);
      desvio vs fair value — ≤−20% subvalorizado · −20% a +50% corredor justo · >+50% aquecido.
    - **BTC ATH Drawdown**: queda desde o maior preço histórico do BTC e dias desde o ATH
      (separado do ATH do patrimônio).
    - **Puell Multiple**: emissão diária em USD (subsídio de bloco da era × 144 × preço) ÷
      média de 365d — ≤0,5 subvalorizado · 0,5–2,5 normal · >2,5 aquecido (eras de halving:
      50 → 25 → 12,5 → 6,25 → 3,125…).
  - Cada indicador exige um mínimo de histórico (200d, 1400d, 15 meses, 350d…): mostrar
    "dados insuficientes — faltam X dias" em vez de zero; razões funcionam em BRL e USD;
    valores em USD (Power Law, ATH, Puell) usam a série USD ou o câmbio atual.
  - Documentar fórmulas, limiares e testes com série sintética.

- [x] **R11 — Indicadores de mercado (rede + cache, job automático como no Valt)**
  - **Rainbow Chart** (zona atual e faixas, de "Fire Sale" a "Maximum Bubble Territory"),
    **Fear & Greed** (0–100 + classificação) e **Dominância do BTC** (%), com fallback opcional
    de Mayer/Rainbow em fonte externa.
  - **Sempre opt-in**: comando `satofre indicators-fetch`, tecla na aba Indicadores ou tool MCP;
    nenhuma rede automática em background; timeout curto, tratamento de erro/rate-limit e
    mensagem clara de "sem internet / última atualização".
  - Tabela `indicator_cache` (chave, valor, `fetched_at`, fonte, json) incluída no backup;
    selo **desatualizado** quando >24h; alternativa offline de colar JSON/valores manualmente.
  - Fontes documentadas: charts.bitcoin.com (`/api/v1/charts/mayer`, `/rainbow`),
    alternative.me (`/fng/`) e CoinGecko (`/global`).
  - MCP: `get_indicators` e `fetch_indicators` (opt-in).

- [ ] **R12 — Simulação de preço e polimento**
  - **Simulação de preço do BTC** como barra/modo global dos Relatórios: definir preço
    customizado, selo `SIMULAÇÃO`, botão/tecla reset; afeta patrimônio, cards ligados a preço,
    evolução e cenários, sempre marcando valores simulados e respeitando a privacidade `o`.
  - Card **Preços simulados**: cenários de patrimônio para preços hipotéticos (ex.: 50%, 100%,
    200% do preço atual ou preço informado).
  - Revisão final de ajuda `?`, atalhos, rodapé, MCP (novos relatórios e simulação) e testes de
    regressão dos números (somas, variações %, snapshots, indicadores).

- [ ] **R13 — opcional: Empréstimos e alavancagem**
  - Só se entrar modelo de dados de empréstimos garantidos em BTC/alavancagem: card de posições
    alavancadas (stack alavancada, exposição, %, resultado, preço BTC p/ ATH), card de
    empréstimos (dívida, LTV médio/ponderado, APR, colateral, % da stack, saúde, maior LTV,
    distância e preço de liquidação, juros/fees, próxima parcela) e gráficos de custo mensal
    (juros + taxas) e distância da liquidação. Sem esse modelo de dados, fica fora do escopo.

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

## Licença

MIT — veja [LICENSE](LICENSE).
