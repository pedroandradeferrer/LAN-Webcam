# LAN Webcam

Use a câmera do Android no OBS pelo Wi-Fi. O vídeo vai direto do celular para o PC pela rede local. Dá para trocar de lente, ajustar o zoom em aparelhos compatíveis e remover o fundo sem sair da transmissão.

[Baixar para Windows x64 · 0.4.1 prévia](https://github.com/pedroandradeferrer/LAN-Webcam/releases/download/v0.4.1-preview/LAN-Webcam-0.4.1-Windows-x64.zip) · [Notas da versão](https://github.com/pedroandradeferrer/LAN-Webcam/releases)

**O ZIP contém só o receptor para Windows.** Você precisa ter o LAN Webcam 0.4.0 instalado no Android. O [código do app Android](native/android) está disponível, mas ainda não há APK para baixar nesta prévia.

## Conectar o celular

1. Conecte o celular e o PC à mesma rede. O PC pode estar ligado por cabo.
2. Extraia o ZIP inteiro e abra `LAN Webcam 0.4.1.exe`. Mantenha a pasta `_internal` ao lado do executável.
3. No celular, digite o IP e o PIN que aparecem no PC. Confira o certificado e autorize a conexão no computador.
4. Escolha **Aceitar e lembrar** se quiser reconectar sem digitar o PIN na próxima vez.

## Usar no OBS

No receptor, clique em **Copiar URL para OBS**. No OBS, abra **Fontes → + → Navegador** e cole a URL. Não compartilhe essa URL.

| Celular | Largura | Altura |
| --- | ---: | ---: |
| Deitado | 1920 | 1080 |
| Em pé | 1080 | 1920 |

Para trocar o fundo, selecione **Remover fundo** no receptor e coloque uma imagem ou outra cena abaixo da câmera na lista de fontes do OBS.

Para usar no Meet, Discord ou Zoom, clique em **Iniciar câmera virtual** no OBS. Depois, escolha **OBS Virtual Camera** no aplicativo da chamada.

## Se a imagem não aparecer

- **Sem vídeo no PC** — confira se os dois dispositivos estão na mesma rede e se o Firewall do Windows permite o receptor na rede privada. Não é preciso abrir portas no roteador.
- **Com vídeo no PC, mas sem imagem no OBS** — confira se a fonte é do tipo **Navegador** e se a URL veio do receptor aberto nesse PC.
- **Sessão bloqueada** — consulte `%LOCALAPPDATA%\LanWebcamNative\receiver.log` antes de tentar novamente.

[Guia técnico](native/README.md) · [Versões e commits](docs/versoes.md) · [Reportar um problema](https://github.com/pedroandradeferrer/LAN-Webcam/issues)
