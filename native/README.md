# LAN Webcam 0.4.3

[Baixar a prévia para Windows x64](https://github.com/pedroandradeferrer/LAN-Webcam/releases/tag/v0.4.3-preview) · [Próximas versões](../docs/roadmap.md)

Extraia a pasta inteira. Abra o receptor e conecte o LAN Webcam 0.4.0 no Android. O ZIP não inclui APK.

Se a fila de vídeo encher, o receptor descarta o atraso e pede uma imagem completa ao celular. Se o vídeo não voltar em dez segundos, o receptor encerra a sessão e limpa a imagem no OBS. Toque em Conectar no celular. A fonte do OBS e a autorização salva permanecem válidas.

Ao atingir 560 MiB, o receptor pausa as conexões até o consumo cair abaixo de 480 MiB. O limite rígido de 768 MiB continua ativo. Se o receptor indicar falha crítica, encerre o aplicativo e consulte o log.

## Registro de falhas e proteção

O receptor corrigido grava `%LOCALAPPDATA%\LanWebcamNative\receiver.log` com até três cópias anteriores de 512 KiB cada. Registra horário local, etapa, classe da exceção e arquivos com números de linha. A cada 30 segundos registra memória privada em MiB e contagens de trilhas e visualizadores. Omite o texto bruto de exceções, PIN, token, endereço e mídia. Se o diretório estiver indisponível ou o processo cair abruptamente, o último registro pode faltar.

Uma falha crítica bloqueia novos pareamentos, descarta quadros e tenta fechar WebRTC, celular e fontes OBS. Um cliente OBS lento ou com erro de decodificação é desconectado individualmente. Perda comum de rede permite nova sessão. O limite preventivo é 560 MiB e o teto de memória comprometida do Job Object é 768 MiB. A proteção precisa ser confirmada antes da inicialização. Ela não limita OBS ou VRAM.

Se o laço de rede ficar sem responder por mais de 20 segundos, uma thread separada tenta registrar `watchdog.loop` e encerrar o processo com código 71. A saída forçada durante o fechamento usa 72. Esse mecanismo pode disparar após suspensão do Windows e depende de o Python ainda conseguir executar a thread. Uma saída forçada pode interromper a limpeza.

## Validação pendente em nuvem

O GitHub Actions utiliza Windows hospedado, loopback e Qt fora da tela. Gera um APK temporário para testar o download. Não publica binários. A validação com câmera real e OBS permanece pendente.

## Instalação lado a lado

- A referência continua em Iniciar.cmd e LAN-Webcam-0.3.4.apk. A linha 0.4 tem pasta, pacote Android, credenciais e portas separados. A câmera pertence a uma sessão de cada vez. Pare a captura antes de alternar os apps.
- No Windows permita a rede privada apenas. O receptor usa HTTPS/WSS 8273 no IP selecionado, descoberta UDP 8274 e WebRTC UDP dinâmico. Não encaminhe portas. A fonte do OBS usa 127.0.0.1:8272. Não há STUN/TURN externo.
- Para Android 10+ ARM64 use assets/LAN-Webcam-0.4.0.apk por USB ou o QR da janela. Verifique o certificado SHA-256 no PC antes de confiar no download local. Instale LAN Webcam 0.4 ao lado do antigo. A assinatura é local. O QR baixa o arquivo, o PIN autoriza a conexão.
- Digite IP e PIN, confira o certificado e aceite no PC. Aceitar e lembrar autoriza o telefone para sessões posteriores. Revogue no receptor se necessário. O PIN temporário vale 120 s. O permanente é opcional. Chaves privadas protegidas com DPAPI em %LOCALAPPDATA%/LanWebcamNative.
- Comece com captura automática. Microfone opcional. A transmissão automática ao abrir o app exige autorização anterior e pode ser desativada no telefone. A notificação permite parar.
- No OBS crie outra fonte Navegador com Copiar URL para OBS. Mantenha a antiga. Configure as dimensões na mesma proporção da captura, por exemplo 1920 × 1080 na horizontal. Para remover fundo use a fonte sobre uma imagem. Para áudio ative o controle de áudio pelo OBS. Proteja a URL. A única página HTML é o adaptador de saída carregado pelo OBS.
- O painel nativo recebe os quadros decodificados. Para a saída local do OBS esta prévia usa JPEG 94 e máscara separada. Pode haver diferenças na nitidez, CPU, sincronização de áudio e atraso. Esta versão não migra os favoritos, o controle obs-websocket, Unity Capture ou o cliente Chrome. Continuam disponíveis na versão anterior.

## Comparação antes da migração

1. No S20 FE, use suporte fixo, mesma lente, distância, luz, texto fino e objetos em movimento. Desative os efeitos e o modo manual. Use 1080p30 e teto de 10 Mbps em ambas.
2. Compare separadamente prévia e OBS em escala de 100%, após estabilizar por 30 s. Anote resolução, FPS, nitidez, orientação, fluidez, carga no PC e temperatura. Compare o atraso filmando um cronômetro ao lado de cada prévia.
3. Teste câmera frontal e traseira, tela bloqueada por 10 minutos, bandeja, recorte, desfoque, microfone, parada e retorno após perda de rede. Não substituir a referência antes de confirmar esses pontos.

## Desenvolvimento

Ambiente Windows Python 3.12 em ../.tools/desktop, dependências em requirements.txt. Execute os scripts a partir da raiz do projeto. Android usa JDK 25 e ferramentas em native/.tools/mobile. Crie native/.tools/mobile/out. Execute native/android/deps.ps1 em ambiente novo, depois native/android/build.ps1. Preserve a chave local para atualizações. Execute native/build.ps1 com o app fechado. O empacotamento substitui apenas a pasta de distribuição 0.4.3.

O fluxo develop-042 compara a referência e a candidata em processos separados. measure.py mede a etapa de mídia em memória privada após cada quadro, sem Qt ou rede. transport.py inclui emissor, receptor e consumidor da saída na mesma máquina, valida autenticação, reconexão e vídeo Full HD. Execute apenas em Windows descartável na nuvem.

