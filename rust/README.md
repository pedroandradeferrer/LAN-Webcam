# LAN Webcam Rust

Receptor para Windows x64 e APK Android 0.4.0. O programa recebe H.264 por WebRTC na rede local. A janela usa egui e wgpu. O executável já inclui o ícone e o modelo de recorte.

## Conectar

1. Feche o receptor anterior. Baixe o executável Rust em [Releases](https://github.com/pedroandradeferrer/LAN-Webcam/releases). Se houver mais de uma rede, escolha o IP da rede do celular e clique em **Usar esta rede**.
2. No Android, escolha novo pareamento e digite IP e PIN. Deixe o microfone desligado. O PIN temporário vale por dois minutos.
3. Abra **Certificado SHA-256** no PC e compare os 64 caracteres com os do Android. Confirme no celular se coincidirem. No PC, confira o IP do pedido e escolha **Aceitar uma vez** ou **Aceitar e lembrar**.
4. Para reconectar, use a conexão salva no APK. Se o endereço mudar e o celular não encontrar o PC, digite o novo IP e faça outro pareamento.

O PIN permanente continua pedindo confirmação para um novo dispositivo. A opção de lembrar autoriza um celular a voltar sem nova confirmação. Outro aparelho lembrado substitui o anterior. Para remover o acesso, desconecte e clique em **Revogar autorização**.

O Windows protege a identidade e as preferências de pareamento com DPAPI em `%LOCALAPPDATA%\LanWebcamRust\pair.dpapi`. Só o resumo do token fica no PC. Use uma rede privada de confiança. O receptor usa WSS na porta TCP 8273 e WebRTC por UDP, sem STUN ou TURN externo. Não encaminhe portas do roteador.

## OBS e reuniões

Clique em **Copiar URL para OBS**, adicione uma fonte **Navegador** e cole a URL. Use 1920 × 1080 em paisagem ou 1080 × 1920 em retrato. Para remover o fundo, selecione **Remover fundo** e coloque outra fonte abaixo da câmera. Para o Meet, inicie a câmera virtual no OBS e selecione OBS Virtual Camera.

A saída só escuta em 127.0.0.1 na porta TCP 8272. A URL é secreta e muda a cada abertura. O indicador de fonte ativa significa que um cliente autorizado pediu imagens recentemente. A saída usa JPEG e uma máscara de transparência opcional. A prévia usa até 15 FPS e a fonte local solicita até 30 FPS.

## Controles

- **1 a 5** solicitam limites de 1,5 / 3,5 / 6 / 10 / 15 Mbps. A taxa real depende da câmera e da rede.
- **P** pausa apenas a prévia. **S** encerra a conexão. **O** copia a URL da fonte e **D** copia o diagnóstico de vídeo.
- **Configuração manual** troca o modo da câmera. Os ajustes disponíveis dependem da lente e do Android.
- Em **Painel de efeitos**, combine recorte ou desfoque, preto e branco, negativo, pixelização e Stop Motion. Ative o atalho global **Ctrl + F1** para alternar entre 1 FPS e a velocidade original. Os FPS de entrada continuam indicando a decodificação.
- **DVD** move a câmera em fundo transparente. **Segurança** usa preto e branco, relógio e 5 FPS. **Discada** pixeliza a 2 FPS. **Slides** troca a imagem a cada segundo com uma transição. **Atraso** armazena de 1 a 3 segundos em memória, com até 32 quadros reduzidos a 480 pixels no lado maior e 10 FPS. Os presets com velocidade própria substituem o Stop Motion.
- Para voltar da bandeja, clique com o botão direito no ícone e escolha **Abrir LAN Webcam**.

## Desempenho e limites

A memória privada é o comprometimento do processo. O limite de proteção é 768 MiB. Se atingido, o Windows pode encerrar o receptor. A porcentagem da GPU representa o motor mais ocupado do processo e inclui a interface. D3D11 indica saída do decodificador em textura. OpenH264 é o caminho de CPU. A segmentação por Windows ML tenta DirectX e permite CPU se o dispositivo não for compatível.

Esta prévia experimental recebe uma câmera por vez e não fornece áudio ou driver próprio. A 0.4.4 continua disponível em separado.

## Compilar

Use Windows x64, Rust MSVC, Visual C++ e Windows SDK com C++/WinRT. No diretório `rust`, execute os passos de conversão do modelo e compilação do [workflow](../.github/workflows/rust.yml). Python só participa da conversão do modelo durante o build. O arquivo ONNX gerado é embutido no executável. O GitHub Actions valida antes de publicar. O visualizador antigo `lan-webcam-preview.exe` não faz parte do download.

## Rust 0.2.1 e placas Radeon

A preferência no Windows x64 é pelo componente AVC do AMD AMF instalado com o driver. O aplicativo tenta apenas a DLL do sistema e exige que o componente declare aceleração de hardware. A indicação **AMD AMF** aparece depois que o primeiro quadro NV12 da superfície DX11 foi recebido e convertido. Em caso de falha ao iniciar, o receptor tenta Media Foundation. Uma falha durante a decodificação ativa a alternativa OpenH264 por CPU.

**MF · D3D11** informa o tipo de superfície do Windows, sem garantir uso do decodificador físico. **GPU vídeo** mede os motores Video Decode e Video Codec do processo quando expostos pelo Windows. **GPU máx.** considera também o desenho da janela e o recorte. Pressione **D** durante a transmissão para copiar as informações do caminho ativo.

Em Full HD a textura da prévia usa metade da largura e altura. A imagem encaminhada ao OBS continua no tamanho recebido. O uso de CPU da recompressão JPEG e o uso de memória do driver variam conforme a máquina.

Para compilar, disponibilize os [cabeçalhos AMF 1.4.33](https://github.com/GPUOpen-LibrariesAndSDKs/AMF/tree/e8c7cd7c10d4e05c1913aa8dfd2be9f9dbdb03d6/amf/public/include) em `amf-sdk/amf/public/include` na raiz do repositório. A automação faz isso apenas na compilação. Nenhuma DLL da AMD acompanha o executável.
