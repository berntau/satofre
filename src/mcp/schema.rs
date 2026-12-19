use serde_json::{json, Value};

pub(super) fn tools_list() -> Value {
    json!([
        {
            "name": "get_accounts",
            "description": "Lista as contas com saldo atual (fiat em centavos e em reais; bitcoin em sats).",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "get_categories",
            "description": "Lista as categorias cadastradas.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "get_transactions",
            "description": "Lista transações com filtros opcionais. Datas em AAAA-MM-DD.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "from": { "type": "string", "description": "data inicial AAAA-MM-DD" },
                    "to": { "type": "string", "description": "data final AAAA-MM-DD" },
                    "account": { "type": "string", "description": "nome da conta" },
                    "category": { "type": "string" },
                    "search": { "type": "string", "description": "busca em descrição/categoria/conta" },
                    "limit": { "type": "integer", "description": "máximo de linhas (padrão 50)" }
                }
            }
        },
        {
            "name": "add_transaction",
            "description": "Lança uma despesa (amount negativo) ou receita (positivo). amount na moeda da conta: reais para conta fiat (ex.: -25.00), BTC para conta bitcoin (ex.: -0.0005). Cria a categoria se não existir.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "date": { "type": "string", "description": "AAAA-MM-DD" },
                    "description": { "type": "string" },
                    "amount": { "type": "number", "description": "negativo = despesa, positivo = receita (na moeda da conta)" },
                    "account": { "type": "string" },
                    "category": { "type": "string" },
                    "excluded": { "type": "boolean", "description": "excluir de relatórios (padrão false)" }
                },
                "required": ["date", "description", "amount", "account", "category"]
            }
        },
        {
            "name": "add_transfer",
            "description": "Transferência entre duas contas (ex.: compra de BTC: conta BRL -> conta BTC). Cria as duas pernas ligadas; excluded padrão true.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "date": { "type": "string", "description": "AAAA-MM-DD" },
                    "description": { "type": "string" },
                    "from_account": { "type": "string" },
                    "to_account": { "type": "string" },
                    "from_amount": { "type": "number", "description": "valor positivo na moeda da conta de origem" },
                    "to_amount": { "type": "number", "description": "valor positivo na moeda da conta de destino" },
                    "category": { "type": "string", "description": "opcional (padrão Investimento)" },
                    "excluded": { "type": "boolean", "description": "padrão true" }
                },
                "required": ["date", "description", "from_account", "to_account", "from_amount", "to_amount"]
            }
        },
        {
            "name": "delete_transaction",
            "description": "Exclui uma transação pelo id (se for transferência, exclui as duas pernas).",
            "inputSchema": {
                "type": "object",
                "properties": { "id": { "type": "integer" } },
                "required": ["id"]
            }
        },
        {
            "name": "set_price",
            "description": "Cadastra o preço do BTC em BRL numa data (usado para valorizar em reais e sats).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "date": { "type": "string", "description": "AAAA-MM-DD" },
                    "btc_brl": { "type": "number" }
                },
                "required": ["date", "btc_brl"]
            }
        },
        {
            "name": "set_fx",
            "description": "Define o câmbio de uma moeda para BRL (ex.: USD -> 5.7373), usado nos ativos.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "currency": { "type": "string" },
                    "brl": { "type": "number" }
                },
                "required": ["currency", "brl"]
            }
        },
        {
            "name": "get_net_worth",
            "description": "Patrimônio atual: contas BRL, bitcoin (sats e R$), ativos e total em R$ e sats.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "get_month_summary",
            "description": "Resumo de um mês: receitas, despesas, sobra, fluxo em BTC e despesas por categoria.",
            "inputSchema": {
                "type": "object",
                "properties": { "month": { "type": "string", "description": "AAAA-MM (padrão: mês atual)" } }
            }
        },
        {
            "name": "get_monthly_totals",
            "description": "Totais mensais: patrimônio, % vs mês anterior e ano anterior, receitas/despesas fiat, BTC comprado/vendido/renda/despesas.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "end_month": { "type": "string", "description": "AAAA-MM (padrão: mês atual)" },
                    "months": { "type": "integer", "description": "quantidade de meses (padrão 12)" }
                }
            }
        },
        {
            "name": "get_wealth_series",
            "description": "Série mensal de patrimônio (R$ e sats) dos últimos N meses.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "end_month": { "type": "string", "description": "AAAA-MM (padrão: mês atual)" },
                    "months": { "type": "integer", "description": "padrão 12" }
                }
            }
        },
        {
            "name": "get_burn_rate",
            "description": "Burn rate do mês: gasto até agora, média diária, projeção de fechamento, mediana 12m e comparação.",
            "inputSchema": {
                "type": "object",
                "properties": { "month": { "type": "string", "description": "AAAA-MM (padrão: mês atual)" } }
            }
        },
        {
            "name": "get_fixed_vs_variable",
            "description": "Despesas fixas (vinculadas a despesa fixa) vs variáveis no mês.",
            "inputSchema": {
                "type": "object",
                "properties": { "month": { "type": "string", "description": "AAAA-MM (padrão: mês atual)" } }
            }
        },
        {
            "name": "get_statistics",
            "description": "Estatísticas: mediana de despesas 12m (e YoY), mediana em sats e cobertura do patrimônio em meses.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "get_sats_metrics",
            "description": "Sats ganhos e gastos por mês (convertendo fiat pelo preço da data) e stack velocity.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "end_month": { "type": "string", "description": "AAAA-MM (padrão: mês atual)" },
                    "months": { "type": "integer", "description": "padrão 12" }
                }
            }
        },
        {
            "name": "set_excluded_category",
            "description": "Exclui (ou inclui de volta) uma categoria dos relatórios analíticos (burn rate, fixas vs variáveis, estatísticas).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "excluded": { "type": "boolean", "description": "true = excluir; false = incluir de volta" }
                },
                "required": ["name", "excluded"]
            }
        },
        {
            "name": "get_indicators",
            "description": "Indicadores do mercado BTC: Mayer Multiple, Rainbow, Medo & Ganância, Dominância, 200W MA, RSI 14M, Pi Cycle, Power Law, ATH drawdown e Puell — com leitura, fonte e idade do dado; inclui preço atual BTC/BRL, BTC/USD, USD/BRL e variações.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "update_market_data",
            "description": "Busca online (Coinbase, Binance, Frankfurter, charts.bitcoin.com, alternative.me, CoinGecko) e grava: preço do BTC hoje, histórico diário BTC/BRL, câmbio USD e indicadores. Só faz GETs públicos.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "get_ath",
            "description": "Máxima histórica do patrimônio (R$) e stack máximo (sats), com datas e variação.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "get_fixed_expenses",
            "description": "Lista as despesas fixas com status no mês (pago/pendente/inativa).",
            "inputSchema": {
                "type": "object",
                "properties": { "month": { "type": "string", "description": "AAAA-MM (padrão: mês atual)" } }
            }
        },
        {
            "name": "add_fixed_expense",
            "description": "Cadastra uma despesa fixa mensal (valor em reais para conta fiat, ou BTC para conta bitcoin).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "amount": { "type": "number" },
                    "day": { "type": "integer", "description": "dia do mês (1-28)" },
                    "account": { "type": "string" },
                    "category": { "type": "string" }
                },
                "required": ["name", "amount", "day", "account", "category"]
            }
        },
        {
            "name": "pay_fixed_expense",
            "description": "Lança o pagamento de uma despesa fixa num mês (cria transação vinculada; amount opcional sobrescreve o valor).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "nome da despesa fixa" },
                    "month": { "type": "string", "description": "AAAA-MM (padrão: mês atual)" },
                    "amount": { "type": "number", "description": "opcional; na moeda da conta" }
                },
                "required": ["name"]
            }
        },
        {
            "name": "get_assets",
            "description": "Lista os ativos (ações, cripto, ETF...) com quantidade, preço, valor e dividendo diário estimado (por ação e total em sats).",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "set_asset_dividend",
            "description": "Define o dividendo por ação POR DIA de um ativo, na moeda do ativo (ex.: SATA = 0.0502 USD/dia). Use 0 para zerar. O app estima o total diário em R$ e sats. Com credit_account, o app lança sozinho, a cada dia de pregão (sem fim de semana; USD sem feriados da NYSE), o dividendo estimado nessa conta (categoria Rendimentos), a partir de since; dias já lançados à mão são pulados.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "dividend_per_share": { "type": "number" },
                    "credit_account": { "type": "string", "description": "opcional: conta que recebe o dividendo todo dia (ex.: Roxom); \"\" desliga" },
                    "since": { "type": "string", "description": "opcional: primeiro dia a creditar, YYYY-MM-DD (padrão: hoje)" }
                },
                "required": ["name", "dividend_per_share"]
            }
        },
        {
            "name": "add_asset",
            "description": "Adiciona um ativo (kind: Ação, ETF, Cripto, Commodity ou Outro).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "kind": { "type": "string", "description": "Ação|ETF|Cripto|Commodity|Outro" },
                    "quantity": { "type": "number" },
                    "price": { "type": "number" },
                    "currency": { "type": "string", "description": "ex.: USD ou BRL" },
                    "dividend_per_share": { "type": "number", "description": "opcional: dividendo por ação por dia na moeda do ativo" }
                },
                "required": ["name", "kind", "quantity", "price", "currency"]
            }
        },
        {
            "name": "update_asset",
            "description": "Atualiza quantidade e/ou preço de um ativo pelo nome.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "quantity": { "type": "number" },
                    "price": { "type": "number" },
                    "dividend_per_share": { "type": "number" }
                },
                "required": ["name"]
            }
        },
        {
            "name": "get_profiles",
            "description": "Lista os perfis de preço médio (ex.: Bitcoin) com sats, custo, preço médio e resultado.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "add_profile",
            "description": "Cria um perfil de preço médio.",
            "inputSchema": {
                "type": "object",
                "properties": { "name": { "type": "string" } },
                "required": ["name"]
            }
        },
        {
            "name": "add_profile_line",
            "description": "Adiciona uma linha a um perfil de preço médio. kind: buy|sell|setup. sats = quantidade; amount_brl = total em reais.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "profile": { "type": "string" },
                    "kind": { "type": "string", "description": "buy | sell | setup" },
                    "date": { "type": "string", "description": "AAAA-MM-DD" },
                    "sats": { "type": "integer" },
                    "amount_brl": { "type": "number" },
                    "comment": { "type": "string" }
                },
                "required": ["profile", "date", "sats", "amount_brl"]
            }
        }
    ])
}

// ------------------------------------------------------------------ helpers
