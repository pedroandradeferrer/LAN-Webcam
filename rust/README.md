# LAN Webcam em Rust

O `receiver.exe` recebe vídeo H.264 diretamente do APK Android 0.4.0. O programa abre uma janela de prévia no Windows e não precisa do receptor Python.

## Pareamento

1. Feche outros receptores que usem a porta 8273. Abra o `receiver.exe`. Se houver mais de uma rede, escolha o IP da rede do celular com a seta direita e pressione Enter.
2. No Android, use um novo pareamento com o IP e o PIN da janela. Deixe o microfone desligado. O PIN vale por dois minutos.
3. Compare os 64 caracteres do SHA-256 no celular e no PC. Se coincidirem, confirme no celular. Confira o IP do pedido no PC e pressione A para aceitar ou N para recusar.
4. Pressione S para desconectar e gerar outro PIN. Esc fecha o receptor.

O certificado muda a cada abertura. A conexão salva do receptor anterior não serve para este protótipo. Use uma rede privada de confiança com TCP 8273 e UDP local permitidos. O receptor usa WSS e WebRTC sem servidores STUN ou TURN externos. Não abra portas no roteador.

## Limites

Uma câmera por vez, vídeo H.264 até 1920 × 1080 ou 1080 × 1920, taxa solicitada de 3,5 Mbps. Ainda faltam saída para OBS, efeitos, áudio, controles da câmera e pareamento persistente. O Windows limita a memória comprometida do processo a 768 MiB. Se o limite for atingido o programa pode fechar.

## Validação

O GitHub Actions compila no Windows e executa os testes em Rust. O teste de vídeo conecta dois participantes WebRTC no mesmo runner e compara as cores após a decodificação. Isso não mede desempenho em Wi-Fi nem valida o codificador de um aparelho específico.

## Visualizador antigo

O binário separado `lan-webcam-preview.exe` continua disponível para ler a saída do receptor anterior. Copie a URL para OBS e pressione V na janela do visualizador. A URL contém um segredo de acesso.
