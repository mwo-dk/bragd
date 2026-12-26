# Two makes that fetch the network themselves, checked only by the start of its name; one told nnue=no fetches nothing.
FROM scratch AS build
RUN curl -fsSLo sf.tar.gz https://example.org/sf.tar.gz \
 && echo "0cfd9396438798cc68f5c0d5fa0bb458bb8ffff7de06add841aaeace86bec1f1  sf.tar.gz" | sha256sum -c -
RUN cd src && make -j"$(nproc)" build ARCH=x86-64 COMP=gcc
RUN cd src && make net
RUN cd src && make build ARCH=x86-64 nnue=no
