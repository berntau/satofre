# Segurança: backup e banco criptografado

Voltar ao [README](../README.md).

### Backup criptografado (levar para outro PC)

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
- O `satofre.db` fica em texto claro, a menos que você o criptografe com `encrypt` (abaixo).

### Banco criptografado com senha (SQLCipher)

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

### Privacidade

- Dados 100% locais; sem telemetria. A rede só é usada para baixar cotações públicas (Coinbase, Binance, Frankfurter, bitcoin.com, alternative.me, CoinGecko) — nada é enviado. Use `--offline` para desligar.
- Seus dados são o arquivo `satofre.db` — faça `satofre backup` com regularidade.
