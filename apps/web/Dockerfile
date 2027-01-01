# Local instrument image only. Build from the staged runtime, never the repo.
FROM docker.io/library/debian:trixie-slim@sha256:110eb7328fd5fe79e6ffe98b9049db1d444f645f6978f5b3575aefdf998d4dea
COPY studio-web /usr/local/bin/studio-web
COPY site/ /srv/
USER 1000:1000
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/studio-web", "/srv", "--container"]
