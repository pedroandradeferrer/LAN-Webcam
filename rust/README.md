# Visualizador experimental em Rust

O protótipo lê a saída local do LAN Webcam 0.4.3 para Windows. Requer o receptor em execução e ocupa uma das quatro vagas de visualização. Não conecta diretamente ao telefone.

Copie a URL para OBS no receptor. Abra o visualizador e pressione V. Esc fecha a janela. O endereço é lido da área de transferência apenas ao pressionar V. A conexão é restrita a 127.0.0.1 e o segredo fica na memória do processo. Não publique a URL.

A janela preserva as proporções. O quadriculado indica transparência. Não há áudio, câmera virtual, sinalização WebRTC ou modelo de segmentação no executável Rust. O tamanho do visualizador não representa o custo de um receptor completo.
