# Build context: the Linux musl release directory. Select one service with --target.
FROM scratch AS cala-pair
COPY cala-pair /cala-pair
USER 65532:65532
ENV CALA_PAIR_LISTEN=0.0.0.0:8799
EXPOSE 8799
ENTRYPOINT ["/cala-pair"]

FROM scratch AS cala-relay
COPY cala-relay /cala-relay
USER 65532:65532
ENV CALA_RELAY_LISTEN=0.0.0.0:4320
EXPOSE 4320
ENTRYPOINT ["/cala-relay"]
