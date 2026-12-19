# Roadmap

- [x] Fase 0 — schema, import do CSV do Valt, saldos, TUI somente-leitura
- [x] Fase 1 — CRUD pela TUI (despesa/receita/transferência), contas, categorias, filtros e busca
- [x] Fase 2 — relatórios (totais do mês, por categoria, patrimônio, ATH, stack máximo)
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

- [x] **R6 — Relatórios em abas (reorganização)**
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
  - *Plano original abaixo. Na prática a busca virou automática (ao abrir e a cada 15 min,
    desligável com `--offline`), o cache é a tabela `market_cache` e as tools MCP são
    `get_indicators` / `update_market_data`. Ver [mercado.md](mercado.md).*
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
