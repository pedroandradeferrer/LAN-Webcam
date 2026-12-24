# 0.4.2 em desenvolvimento

[Execução 51522210971](https://github.com/pedroandradeferrer/LAN-Webcam/actions/runs/51522210971) da revisão 5962960 contra a693e97 (0.4.1). Dois ambientes hospedados com quatro processadores lógicos cada. Os 11 testes de componentes, transporte, prévia e abertura do executável passaram em ambos.

## Remoção de fundo em Full HD

Cada célula mostra 0.4.1 → 0.4.2. O teste isolado mede duas séries de 90 quadros de recorte por processo, com e sem o custo inicial de carregar o modelo. RAM privada amostrada após cada quadro. As versões rodam em sequência em processos separados. A versão nova produz uma prévia menor. Esta comparação inclui todas as mudanças, sem atribuir o ganho a um único filtro.

| Windows e CPU AMD EPYC | Primeiro ciclo ms/quadro | Segundo ciclo ms/quadro | Mediana MiB no segundo ciclo |
|---|---|---|---|
| 2022 / 7763 | 26,14 → 21,50 | 20,48 → 16,05 | 263,8 → 258,9 |
| 2025 / 9V74 | 22,50 → 17,80 | 17,44 → 12,93 | 264,3 → 258,9 |

## Transporte WebRTC local

Sete períodos de aproximadamente oito segundos por versão e máquina. O pico amostrado inclui todos os efeitos, emissor, receptor e cliente que decodifica a saída. Não inclui o OBS real nem a interface Qt. A variação de pico não evidencia economia global.

| Windows | Quadros de recorte em dois períodos | Pico em MiB |
|---|---|---|
| 2022 | 480 → 481 | 453 → 452 |
| 2025 | 476 → 481 | 453 → 455 |

## Limites

A imagem transmitida foi o ícone do projeto. Os testes numéricos medem borda de contraste, oscilação e transição abrupta. Ainda falta comparar pessoas, cabelo, mãos, movimento e ambientes com pouca luz usando a mesma sequência autorizada. Não houve teste físico com S20 FE, OBS, GPU ou teste prolongado da 0.4.2. Os resultados não constituem aprovação para distribuição.
