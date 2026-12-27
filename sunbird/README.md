# VDOShare para o Discord Phoenix (Sunbird)

Faz o botão **Compartilhar Tela** do Discord Phoenix transmitir pelo [VDO.Ninja](https://vdo.ninja), em segundo plano: nenhuma janela do navegador aparece. Não usa o Go Live do Discord, então nada passa pelos servidores de mídia dele.

> [!WARNING]
> Mods de cliente violam os Termos de Serviço do Discord. Esta versão também usa um **módulo nativo**, que roda com os mesmos poderes do Discord. O código está em [`nativo/vdoshare_nativo.rs`](./nativo/vdoshare_nativo.rs), e a compilação é reproduzível. Use por sua conta e risco.

## Requisitos

- Windows 10 ou 11, x64.
- Discord Phoenix aberto pelo [Sunbird](https://sunbird.tools).
- Google Chrome ou Microsoft Edge instalado.

## Instalação

**Pelo Discord**

1. **Configurações → Sunbird → Plugins**, adicione por link e cole:
   ```
   https://raw.githubusercontent.com/C0ffiz/Discord-VDO-Share/main/sunbird/vdoshare.js
   ```
2. Quando o Sunbird perguntar, clique em **Allow Native Code**. O módulo é baixado deste repositório e só é carregado se o SHA-256 for o que está fixado no plugin.

**Sem internet, ou para reinstalar**

Baixe esta pasta, rode **`Instalar no Sunbird.cmd`**, feche o Discord de vez (ícone ao lado do relógio) e abra de novo pelo Sunbird.

## Uso

1. Em uma chamada, clique em **Compartilhar Tela**, ou digite `/vdoshare` em qualquer conversa.
2. Escolha a tela inteira ou uma janela, o som e o microfone, e clique em **Transmitir ao vivo**. O link para assistir é copiado.
3. Clique no mesmo botão para copiar o link de novo ou encerrar.

**A transmissão para sozinha** quando você sai da chamada, é removido dela, muda de canal, passa a chamada para outro aparelho ou fecha o Discord, para ninguém ficar no ar sem perceber. Se você começou pelo `/vdoshare` fora de uma chamada, ela segue até você encerrar.

| Ajuste do plugin | Para que serve |
|---|---|
| Resolução, FPS e qualidade máxima | Padrão: 1080p, 60 fps, 8000 kbps |
| ID fixo da transmissão | Mantém sempre o mesmo link. Vazio: um link novo a cada vez. Quem tem o link pode assistir. |
| Application ID | Mostra no seu perfil o botão **Assistir Transmissão**. [Como criar](../README.md#application-id-necessário-para-o-botão-do-rich-presence). |

**Som** (a última escolha fica guardada):

| Opção | O que transmite |
|---|---|
| Som do PC, sem o Discord | Jogos, músicas e programas. As vozes da chamada ficam de fora, então quem está nela não se ouve. |
| Só o som do programa da janela escolhida | Apenas o programa que você está mostrando. |
| Som do PC inteiro, com as vozes da chamada | Tudo o que sai nas suas caixas de som. |
| Sem som | Só a imagem. |

**Microfone:** desligado por padrão, e volta a ficar desligado a cada transmissão. Na chamada, as pessoas já ouvem você pelo Discord.

## Diferenças para a versão Electron

- O selo **AO VIVO** e a prévia dentro do Discord não aparecem.
- O ícone do botão continua com o símbolo de bloqueado, mas funciona.
- Resolução e FPS ficam nos ajustes do plugin, não no menu do Go Live.

## Como funciona

- **`vdoshare.js`** é o plugin: a janela de escolha, os ajustes e o controle da transmissão.
- **`vdoshare_nativo.dll`** faz o que um plugin comum não consegue:
  - troca só a janela "Compartilhamento de tela indisponível" (o bloqueio por região) por um aviso ao plugin; a restrição do Discord não é alterada e o Go Live dele nunca é iniciado;
  - controla um Chrome ou Edge sem janela, com perfil próprio, que captura a tela, codifica na placa de vídeo (H.264) quando possível e publica com o SDK do VDO.Ninja;
  - captura o som pela captura por processo do Windows, que permite deixar o Discord de fora;
  - publica o Rich Presence pelo canal local oficial do Discord.
- O módulo procura a função pelos textos que ela usa, não por um endereço fixo, para continuar valendo em outras versões do Discord. Na dúvida, não mexe em nada: a janela original volta a aparecer, e o `/vdoshare` continua funcionando.

Testado no Phoenix 2.0.101989.

## Compilar

`nativo\compilar.cmd` precisa do [Rust](https://rustup.rs) com as ferramentas do Visual Studio. Ele gera o módulo e grava o SHA-256 no plugin. Com o `rustc` 1.100.1, o resultado é idêntico ao arquivo publicado.

## Extra

[`extras/Atualizacoes do Discord.cmd`](../extras/Atualizacoes%20do%20Discord.cmd) trava ou libera as atualizações automáticas do Discord Canary, e trava as do Sunbird.

## Licença

[OSL-3.0](../LICENSE.md), como o resto do projeto.
