# Single-owner Studio appliance. Build from the staged runtime, never the repo.
FROM docker.io/library/debian:trixie-slim@sha256:110eb7328fd5fe79e6ffe98b9049db1d444f645f6978f5b3575aefdf998d4dea
COPY bin/ /usr/local/bin/
COPY samples/ /usr/local/bin/samples/
COPY site/ /srv/
COPY pi/ /usr/local/bin/pi/
COPY modeling/ /usr/local/bin/modeling/
RUN mkdir -m 700 /data && chown 1000:1000 /data
ENV HOME=/tmp/studio
USER 1000:1000
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/studio-web"]
CMD ["/srv", "--container", "--workspace"]
