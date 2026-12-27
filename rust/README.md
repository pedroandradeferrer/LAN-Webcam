# LAN Webcam em Rust

O `receiver.exe` recebe vídeo H.264 diretamente do APK Android 0.4.0. O programa abre uma janela de prévia no Windows e não precisa do receptor Python.

## Pareamento

1. Feche outros receptores que usem a porta 8273. Abra o `receiver.exe`. Se houver mais de uma rede, escolha o IP da rede do celular com a seta direita e pressione Enter.
2. No Android, use um novo pareamento com o IP e o PIN da janela. Deixe o microfone desligado. O PIN vale por dois minutos.
3. Compare os 64 caracteres do SHA-256 no celular e no PC. Se coincidirem, confirme no celular. Confira o IP do pedido no PC e pressione A para aceitar ou N para recusar.
4. Pressione S para desconectar e gerar outro PIN. Esc fecha o receptor.

O certificado muda a cada abertura. A conexão salva do receptor anterior não serve para este protótipo. Use uma rede privada de confiança com TCP 8273 e UDP local permitidos. O receptor usa WSS e WebRTC sem servidores STUN ou TURN externos. Não abra portas no roteador.

## OBS Studio

Pressione O na janela do receptor para copiar o endereço. No OBS, adicione uma fonte **Navegador**, cole a URL e use 1920 × 1080 para paisagem ou 1080 × 1920 para retrato. Para usar no Meet, inicie a câmera virtual do OBS e selecione OBS Virtual Camera no Meet.

O servidor de saída só escuta em 127.0.0.1 na porta TCP 8272. O link dá acesso ao vídeo enquanto o receptor estiver aberto, inclusive após trocar de celular. Não o compartilhe. Ao reabrir o programa, copie a nova URL para a fonte. Se a porta estiver ocupada, feche o outro receptor e reabra o Rust.

A página pede até 30 imagens JPEG por segundo, sem áudio. Há compressão adicional e uso de CPU enquanto a fonte estiver ativa. A saída mantém a proporção. Uma fonte vertical numa cena horizontal deixa espaço nas laterais.

## Controles durante a transmissão

- **1 a 5** solicitam ao Android limites de 1,5 / 3,5 / 6 / 10 / 15 Mbps. O título indica o valor solicitado. A taxa efetiva depende da rede e do aparelho.
- **P** pausa ou retoma a prévia. Minimizar suspende o desenho do vídeo. A prévia usa até cerca de 15 FPS e a fonte OBS continua solicitando até 30 FPS.
- **D** copia os detalhes do diagnóstico de vídeo. A mensagem contém a resolução de entrada, a etapa do decodificador e, quando disponível, o código da falha. Não inclui PIN ou endereço de conexão.
- A barra de título informa a resolução, o caminho de vídeo e a bateria quando o celular envia os dados. O indicador distingue carregamento, bateria cheia e alimentação externa sem carga.

## Decodificação

Após ler o tamanho real do primeiro quadro com o OpenH264, o Windows tenta abrir o decodificador H.264 do Media Foundation com Direct3D 11. O caminho acelerado requer superfícies NV12 do dispositivo de vídeo. A leitura dos pixels e a conversão de cor ainda passam pela CPU. Em caso de falha, o receptor usa o OpenH264 até a próxima sessão.

## Limites

Uma câmera por vez, vídeo H.264 até 1920 × 1080 ou 1080 × 1920, taxa solicitada de 3,5 Mbps. Ainda faltam efeitos, áudio, controles da câmera e pareamento persistente. O Windows limita a memória comprometida do processo a 768 MiB. Se o limite for atingido o programa pode fechar.

## Validação

Para compilar, use o Rust MSVC de 64 bits com Visual C++ e Windows SDK. O GitHub Actions compila no Windows e executa os testes em Rust. O teste de vídeo conecta dois participantes WebRTC no mesmo runner e compara as cores após a decodificação. Isso não mede desempenho em Wi-Fi nem valida o codificador de um aparelho específico.

## Visualizador antigo

O binário separado `lan-webcam-preview.exe` continua disponível para ler a saída do receptor anterior. Copie a URL para OBS e pressione V na janela do visualizador. A URL contém um segredo de acesso.
