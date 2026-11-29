# Image du site de documentation (https://projekt.jibaymcs.fr).
#
# Contexte de build = racine du dépôt, AVEC le dossier .git (les versions de la doc
# sont construites à partir des tags git). La CI fait donc un checkout complet
# (`fetch-depth: 0`, tags inclus) avant :
#   docker build -f deploy/docs/Dockerfile -t projekt-docs .
FROM node:22.23.5-trixie AS build
WORKDIR /depot
COPY . .
RUN cd site && npm ci --no-audit --no-fund
# Évite l'erreur "dubious ownership" de git dans le conteneur.
RUN git config --global --add safe.directory '*'
RUN sh site/scripts/build-versions.sh

FROM nginx:1.31.10-alpine3.24
COPY deploy/docs/nginx.conf /etc/nginx/conf.d/default.conf
COPY --from=build /depot/site/dist /usr/share/nginx/html
EXPOSE 80
