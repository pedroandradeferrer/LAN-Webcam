# CPU, memória e distribuição

[Comparação 0.4.3 e 0.4.4](https://github.com/pedroandradeferrer/LAN-Webcam/actions/runs/52030818300) · [Visualizador em Rust](https://github.com/pedroandradeferrer/LAN-Webcam/actions/runs/52031319870)

## Windows 0.4.4

A prévia do painel é atualizada a aproximadamente 15 FPS com uma entrada de 30 FPS e desativada quando a janela fica oculta. O OBS continua recebendo quadros na resolução de origem. A máscara e o PNG podem ser reutilizados por até 55 ms se o detector de movimento não identificar mudança suficiente. Trocar modo, geração ou resolução invalida o cache.

Tempo de CPU do processo em ms por quadro. Cada par compara 0.4.3 → 0.4.4 na mesma VM, em processos separados. Imagem de teste em 1080p, 30 quadros de aquecimento e 120 medidos, com uma barra móvel no cenário de movimento. O ensaio isolado não mede Qt, tráfego de rede ou uso total do PC.

| Cenário | Server 2022 | Server 2025 |
| --- | --- | --- |
| Original com prévia | 7,81 → 7,16 | 8,07 → 7,03 |
| Recorte estático | 21,22 → 14,19 | 16,54 → 10,81 |
| Recorte em movimento | 17,97 → 18,75 | 15,10 → 14,97 |
| Recorte estático sem janela visível | 18,23 → 11,85 | 15,89 → 9,38 |

O pico amostrado de memória privada do teste completo em loopback caiu 1 MiB em cada máquina (453 → 452 e 454 → 453). Não há evidência de queda substancial de RAM. Os testes de recuperação com VP8 e H.264 passaram. Verificar cabelos, mãos, pouca luz e suavidade ao restaurar a janela antes de publicar.

ZIP de 196.808.421 bytes na 0.4.3 para aproximadamente 165.315.000 na candidata. Extração da candidata em 441.518.317 bytes. O pacote omite o plugin de vídeo FFmpeg do OpenCV, dxcompiler e OpenGL por software. Qt Widgets e PyAV continuam presentes. A compatibilidade com drivers domésticos permanece pendente.

## Rust experimental

A janela conectada à saída da 0.4.3 exibiu 358 imagens originais e 15 com máscara. Executável de 1.147.392 bytes, pico amostrado de 34,3 MiB e média de 7,67% de CPU na VM durante um ensaio curto. Esses valores não incluem o receptor que sinaliza, decodifica WebRTC e segmenta a imagem. O visualizador também decodifica JPEG e PNG, operação que o receptor atual delega à fonte do OBS. Não é uma comparação direta de linguagens.
