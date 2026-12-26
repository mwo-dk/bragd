# The network is in src/ and checked by its full digest before make, which runs without network.
FROM scratch AS build
RUN curl -fsSLo src/nn-37f18f62d772.nnue https://example.org/nn-37f18f62d772.nnue \
 && echo "37f18f62d772f3107e1d6aaca3898c130c3c86f2ab63e6555fbbca20635a899d  src/nn-37f18f62d772.nnue" | sha256sum -c -
RUN --network=none cd src && make -j"$(nproc)" build ARCH=x86-64 COMP=gcc
