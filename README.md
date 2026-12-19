<img src="assets/icon.png" width="110" align="right" alt="satofre">

# satofre

**Finanças pessoais em sats.** App local, em Rust, com duas interfaces sobre o mesmo banco:
janelas e botões (`satofre-gui`) e terminal (`satofre`).

- **Seus dados ficam com você**: um arquivo SQLite na sua máquina. Sem nuvem, sem conta, sem telemetria.
- **Tudo em sats**: cada despesa é convertida pelo preço do BTC na data.
- **Rede só para cotações públicas** do BTC, e dá para desligar com `--offline`.

> `sato` (satoshi) + `fre` (cofre).

<p align="center">
  <img src="assets/screenshots/gui-inicio.png" width="49%" alt="Tela Início da versão gráfica">
  <img src="assets/screenshots/gui-indicadores.png" width="49%" alt="Relatórios › Indicadores na versão gráfica">
</p>
<p align="center"><sub>Capturas com dados fictícios.</sub></p>

## Instalar

Baixe o zip do seu sistema em [Releases](../../releases), extraia e abra:

| Sistema | Arquivo | Janelas | Terminal |
|---|---|---|---|
| Windows | `satofre-windows-x64.zip` | `satofre-gui.exe` | `satofre.exe` |
| Linux | `satofre-linux-x64.zip` | `satofre-gui` | `satofre` |
| macOS | `satofre-macos-arm64.zip` | `satofre-gui` | `satofre` |

O banco `satofre.db` fica ao lado do executável, então a pasta inteira é portátil. Os dois
programas podem ficar abertos juntos: o que você lança em um aparece no outro na hora.

Prefere compilar? `cargo build --release` (detalhes em [docs/desenvolvimento.md](docs/desenvolvimento.md)).

## O que tem

- **Início**: patrimônio total, bitcoin, contas e ativos, com botões rápidos para lançar.
- **Transações**: busca, filtros e edição. Transferências e compras de BTC ligadas.
- **Despesas fixas**: o que já foi pago e o que falta no mês, com pagamento em um clique.
- **Ativos e Preço médio**: portfólio em R$ e sats, custo médio e resultado. Dividendos diários
  (ex.: SATA pagando em sats) são lançados sozinhos a cada dia de pregão na conta que você escolher.
- **Relatórios**: patrimônio, fluxo, sats ganhos × gastos, categorias e **10 indicadores de
  mercado** (Mayer, Rainbow, Medo & Ganância, Pi Cycle, Power Law…) com leitura geral.
- **Segurança**: backup criptografado `.satofre` e banco com senha (SQLCipher).
- **IA**: botão *Pedir ao agente* (tecla `A` na TUI) abre o Claude Code já conectado ao
  satofre: é só dizer "gastei 45,90 no mercado" e confirmar.
- **Privacidade**: tecla `o` (ou botão *ocultar valores*) esconde o patrimônio.

## Começando

```bash
satofre account "Conta Corrente" --currency BRL
satofre account "Carteira BTC" --kind btc
satofre add 2026-01-05 "Salário" 5000.00 "Conta Corrente" Salário
satofre add 2026-01-07 "Supermercado" -150.00 "Conta Corrente" Alimentação
satofre balance
```

Ou simplesmente abra o `satofre-gui` e use os botões. Rodar `satofre` sem argumentos abre a TUI.

**Vem do [Valt](https://github.com/btcdoomguy/valt)?** `satofre import minhas-transacoes.csv`
importa o CSV exportado por ele (contas e categorias são criadas sozinhas). Exemplo de formato em
[`examples/exemplo.csv`](examples/exemplo.csv).

## Comandos

| Comando | O que faz |
|---|---|
| `account <nome> [--kind fiat\|btc] [--currency BRL]` | cria uma conta |
| `add <data> <descrição> <valor> <conta> <categoria>` | lança uma transação (negativo = despesa) |
| `balance` | saldo por conta e patrimônio em R$ e sats |
| `price <data> <btc_brl>` / `price-import <csv>` | cadastra preços do BTC |
| `fx <moeda> <brl>` | câmbio para ativos em moeda estrangeira |
| `market` | atualiza cotações e indicadores online |
| `import <csv>` / `export <csv>` | CSV (formato Valt ou satofre) |
| `backup <arq.satofre>` / `restore <arq.satofre>` | backup criptografado |
| `encrypt` / `rekey` / `decrypt` | senha do banco |
| `exclude-category <nome>` | tira uma categoria dos relatórios analíticos |
| `mcp [--port 5200]` | servidor MCP local |
| `tui` | interface no terminal |

Opções globais: `--db <arquivo>`, `--offline` (ou `SATOFRE_OFFLINE=1`) e senha por `SATOFRE_PASSWORD`.

## Documentação

- [Versão gráfica: telas em detalhe, atalho Linux e Windows](docs/gui.md)
- [TUI: telas e atalhos de teclado](docs/tui.md)
- [Dados de mercado: fontes e atualização](docs/mercado.md)
- [Backup e banco criptografado](docs/seguranca.md)
- [Servidor MCP (Claude Desktop)](docs/mcp.md)
- [Desenvolvimento: compilar, estrutura e modelo de dados](docs/desenvolvimento.md)
- [Roadmap](docs/roadmap.md)

## Licença

MIT. Veja [LICENSE](LICENSE).
