# Versão gráfica (satofre-gui)

Voltar ao [README](../README.md).

<p align="center">
  <img src="../assets/screenshots/gui-inicio.png" width="49%" alt="Tela Início da versão gráfica">
  <img src="../assets/screenshots/gui-indicadores.png" width="49%" alt="Relatórios › Indicadores na versão gráfica">
</p>
<p align="center">
  <img src="../assets/screenshots/gui-transacoes.png" width="49%" alt="Transações na versão gráfica">
  <img src="../assets/screenshots/gui-fluxo.png" width="49%" alt="Relatórios › Fluxo na versão gráfica">
</p>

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

## Linux: atalho no menu

```bash
cp packaging/satofre.desktop ~/.local/share/applications/
cp assets/icon.png ~/.local/share/icons/satofre.png
```

## Windows

No Windows: extraia e **dê dois cliques no `satofre-gui.exe`** (janelas e botões) ou no `satofre.exe` (TUI no terminal). O banco (`satofre.db`) é criado/aberto ao lado do executável, então a pasta inteira é portátil (copie a pasta inteira para backup/mudar de PC).

Para usar os comandos de CLI (importar CSV, lançar por linha de comando), abra o PowerShell ou Windows Terminal na pasta do exe.
