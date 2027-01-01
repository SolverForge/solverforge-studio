# Single-owner Studio appliance. Build from the staged runtime, never the repo.
FROM docker.io/library/rust:1.98.1-slim-trixie@sha256:fce83543909cd5409924a61ce296bdf5bab0fca37f004c0f6c8ef6f4a37bbc59
COPY bin/ /usr/local/bin/
COPY samples/ /usr/local/bin/samples/
COPY site/ /srv/
COPY pi/ /usr/local/bin/pi/
COPY modeling/ /usr/local/bin/modeling/
RUN mkdir -m 700 /data && chown 1000:1000 /data
# Pi clears Rustup's environment. Resolve the real toolchain for both callers.
RUN ln -s "$(rustc --print sysroot)/bin" /opt/rust-bin && mkdir /.cargo && printf '[build]\njobs = 2\n' > /.cargo/config.toml
ENV HOME=/tmp/studio CARGO_HOME=/data/cargo PATH=/opt/rust-bin:$PATH
USER 1000:1000
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/studio-web"]
CMD ["/srv", "--container", "--workspace"]
