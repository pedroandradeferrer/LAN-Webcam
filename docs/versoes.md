# Versões e commits

A partir da 0.4.2, cada versão tem uma branch própria, como `develop/0.4.2`. A `main` recebe a versão quando ela estiver pronta. Correções de documentação podem entrar separadamente.

## Commits

Use um título curto em português que diga o que mudou. Prefira nomes que façam sentido na lista de arquivos do GitHub.

- Corrige rotação da câmera
- Reduz cópias de vídeo
- Ajusta recorte do cabelo

Deixe a motivação, os testes e os números de desempenho no corpo do commit ou no pull request.

## Publicação

1. Abra um pull request da branch da versão para a `main`. Compare a candidata com a versão anterior nas mesmas condições e inclua o link da execução no GitHub Actions.
2. Registre o que ficou sem validação. Identifique como prévia qualquer versão ainda em teste.
3. Use **Squash and merge** com o título `Release v0.4.2` para a versão final ou `Prévia v0.4.2` para uma prévia. Remova do corpo a lista automática de commits. Preserve a branch de desenvolvimento para consulta.
4. Crie a tag no commit integrado. Publique o pacote testado e o SHA-256. Nas notas, liste apenas mudanças visíveis, requisitos e problemas conhecidos.
5. Mantenha as tags e os arquivos das versões anteriores. Atualize o link de download no README quando o novo pacote estiver disponível.
