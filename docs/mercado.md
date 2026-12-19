# Dados de mercado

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
