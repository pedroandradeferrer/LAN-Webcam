# Recuperação do decodificador na 0.4.3

[Windows Server 2022 e 2025](https://github.com/pedroandradeferrer/LAN-Webcam/actions/runs/52026302584) · revisão 94897d6 · referência 2bf6cbb.

O teste mantém a recepção WebRTC Full HD ativa e segura a thread do decodificador até saturar a fila de 16 entradas. A referência 0.4.2 registrou BufferError e bloqueou a sessão com VP8 nos dois ambientes.

Na 0.4.3, a fila descarta o atraso e sinaliza perda ao aiortc 1.18.0. O receptor aguarda um quadro-chave e rejeita saídas anteriores à retomada. O áudio descarta o atraso separadamente. Se o vídeo não voltar em dez segundos após a saturação, a sessão é bloqueada. O limite de memória continua ativo.

| Ambiente | VP8 | H.264 | Tempo até 15 quadros novos após liberar o decodificador |
| --- | --- | --- | --- |
| Windows Server 2022 | 4/4 | 4/4 | 547–562 ms |
| Windows Server 2025 | 4/4 | 4/4 | 531–625 ms |

Cada retomada exigiu pedido de quadro-chave, mesma conexão e mudança visível em 15 quadros na saída para a fonte Navegador. O tempo não inclui a pausa induzida. O cliente de teste recebeu o alvo de 6,5 Mbps ao repetir a saturação com teto de 10 Mbps. O piso de 1,5 Mbps foi respeitado. O ajuste reduz o alvo em 35% no segundo, quarto e sexto eventos em 30 segundos, até o piso. A mudança manual do teto ou uma nova sessão redefine o alvo. O teste verifica a mensagem, sem medir o bitrate de um celular físico.

Os 12 testes de componentes, o transporte com efeitos e a abertura do executável passaram nos dois ambientes. A causa original da lentidão no computador permanece desconhecida. Ainda falta testar Wi-Fi, celular, OBS real e falha prolongada sem quadro-chave.
