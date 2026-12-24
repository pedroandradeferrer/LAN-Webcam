# Receptor Windows 0.4.1

[Instalação e uso com OBS](../README.md) · [Histórico de versões](https://github.com/pedroandradeferrer/LAN-Webcam/releases)

A prévia 0.4.1 requer o app Android 0.4.0 já instalado. Evite usar o executável antigo do Windows 0.4.0, que apresentou falhas de memória.

## Registro de falhas e proteção

O receptor corrigido grava `%LOCALAPPDATA%\LanWebcamNative\receiver.log` com até três cópias anteriores de 512 KiB cada. Registra horário local, etapa, classe da exceção e arquivos com números de linha. A cada 30 segundos registra memória privada em MiB e contagens de trilhas e visualizadores. Omite o texto bruto de exceções, PIN, token, endereço e mídia. Se o diretório estiver indisponível ou o processo cair abruptamente, o último registro pode faltar.

Uma falha crítica bloqueia novos pareamentos, descarta quadros e tenta fechar WebRTC, celular e fontes OBS. Um cliente OBS lento ou com erro de decodificação é desconectado individualmente. Perda comum de rede permite nova sessão. O limite preventivo é 560 MiB e o teto de memória comprometida do Job Object é 768 MiB. A proteção precisa ser confirmada antes da inicialização. Ela não limita OBS ou VRAM.

Se o laço de rede ficar sem responder por mais de 20 segundos, uma thread separada tenta registrar `watchdog.loop` e encerrar o processo com código 71. A saída forçada durante o fechamento usa 72. Esse mecanismo pode disparar após suspensão do Windows e depende de o Python ainda conseguir executar a thread. Uma saída forçada pode interromper a limpeza.

## Testes

O [pacote da prévia](https://github.com/pedroandradeferrer/LAN-Webcam/actions/runs/51508386487) passou pelos testes automatizados em Windows. O [ensaio prolongado](https://github.com/pedroandradeferrer/LAN-Webcam/actions/runs/51501397114) foi interrompido após 40 minutos completos de transmissão local com uma imagem de teste. Ainda falta validar a captura com câmera física e a saída no OBS.

## Conexão e compatibilidade

- No Windows permita a rede privada apenas. O receptor usa HTTPS/WSS 8273 no IP selecionado, descoberta UDP 8274 e WebRTC UDP dinâmico. Não encaminhe portas. A fonte do OBS usa 127.0.0.1:8272. Não há STUN/TURN externo.
- O QR de download aparece apenas em builds que incluem o APK. A prévia pública para Windows não inclui esse arquivo.
- Digite IP e PIN, confira o certificado e aceite no PC. Aceitar e lembrar autoriza o telefone para sessões posteriores. Revogue no receptor se necessário. O PIN temporário vale 120 s. O permanente é opcional. Chaves privadas protegidas com DPAPI em %LOCALAPPDATA%/LanWebcamNative.
- Comece com captura automática. Microfone opcional. A transmissão automática ao abrir o app exige autorização anterior e pode ser desativada no telefone. A notificação permite parar.
- No OBS crie outra fonte Navegador com Copiar URL para OBS. Mantenha a antiga. Configure as dimensões na mesma proporção da captura, por exemplo 1920 × 1080 na horizontal. Para remover fundo use a fonte sobre uma imagem. Para áudio ative o controle de áudio pelo OBS. Proteja a URL. A única página HTML é o adaptador de saída carregado pelo OBS.
- O painel nativo recebe os quadros decodificados. Para a saída local do OBS esta prévia usa JPEG 94 e máscara separada. Pode haver diferenças na nitidez, CPU, sincronização de áudio e atraso.

## Comparação antes da migração

1. No S20 FE, use suporte fixo, mesma lente, distância, luz, texto fino e objetos em movimento. Desative os efeitos e o modo manual. Use 1080p30 e teto de 10 Mbps em ambas.
2. Compare separadamente prévia e OBS em escala de 100%, após estabilizar por 30 s. Anote resolução, FPS, nitidez, orientação, fluidez, carga no PC e temperatura. Compare o atraso filmando um cronômetro ao lado de cada prévia.
3. Teste câmera frontal e traseira, tela bloqueada por 10 minutos, bandeja, recorte, desfoque, microfone, parada e retorno após perda de rede. Não substituir a referência antes de confirmar esses pontos.

## Desenvolvimento

Ambiente Windows Python 3.12 em ../.tools/desktop, dependências em requirements.txt. Execute os scripts a partir da raiz do projeto. Android usa JDK 25 e ferramentas em native/.tools/mobile. Crie native/.tools/mobile/out. Execute native/android/deps.ps1 em ambiente novo, depois native/android/build.ps1. Preserve a chave local para atualizações. Execute native/build.ps1 com o app fechado. O empacotamento substitui apenas a pasta de distribuição 0.4.1.

O teste `native/tests/transport.py` verifica o pareamento, a reconexão, a transmissão WebRTC em Full HD e a saída para a fonte Navegador. O fluxo de testes gera um APK temporário para validar o download.

