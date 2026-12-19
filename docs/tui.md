# TUI (terminal)

Guia completo da interface de terminal (`satofre` ou `satofre tui`). Voltar ao [README](../README.md).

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
| `A` | geral | pedir ao agente: liga o MCP e abre um terminal com o Claude Code conectado ao satofre |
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

**Dividendo automático:** no formulário do ativo (`a`/`e`), preencha *Div./ação/dia* e escolha
em *Creditar em* (`←`/`→`) a conta que recebe. A partir desse dia o app lança sozinho, **em
cada dia de pregão** (sem sábado e domingo; ativos em USD também sem os feriados da NYSE),
`Dividendos <ativo> (dd/mm)`, em Rendimentos, com o valor estimado (quantidade × dividendo ×
câmbio, convertido pelo preço do BTC do dia se a conta for bitcoin). Roda ao abrir e a cada
atualização de mercado, preenche os dias em que o app ficou fechado e pula os dias já lançados à
mão. Para acertar o valor real, edite o lançamento; um crédito apagado não volta. O título do card
mostra `↻ conta` quando está ligado.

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


### Modo privacidade

Tecle **`o`** em qualquer aba: o **patrimônio total** (no Resumo e em Relatórios → "Patrimônio
hoje") vira `••••••` e aparece um selo `● oculto` no topo. No gráfico de evolução, os valores do
eixo e da tabela de meses também são ocultados. Os demais valores (saldos por conta, lançamentos,
categorias) continuam visíveis. Tecle `o` de novo para mostrar.
