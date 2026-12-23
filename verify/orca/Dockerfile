# OrcaSlicer 2.5.4 with the libraries it needs to run from the command line, and Node.js for check.ts
FROM ubuntu:24.04@sha256:541f4bc68ba6724c7bbf055e3f8e9fd1be134f690a5521a22e7904249ed82f09 AS app
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl
WORKDIR /app
RUN curl -fsSLo app https://github.com/OrcaSlicer/OrcaSlicer/releases/download/v2.5.4/OrcaSlicer_Linux_AppImage_Ubuntu2404_V2.5.4.AppImage \
    && echo "aea86c5739040cec064a9e39b60ed3ac2eaa9e8955d2f5a72a2dc021cb91f594  app" | sha256sum -c \
    && chmod +x app && ./app --appimage-extract >/dev/null && chmod -R a+rX squashfs-root

FROM node:24-bookworm-slim@sha256:57701ab7c5e907b8a28c043c4ae5dad66156fc2016bc05602f07d688cf2c0202 AS node

FROM ubuntu:24.04@sha256:541f4bc68ba6724c7bbf055e3f8e9fd1be134f690a5521a22e7904249ed82f09
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    fonts-dejavu-core libegl1 libgl1 libglu1-mesa libopengl0 libgtk-3-0t64 libwebkit2gtk-4.1-0 libsecret-1-0 \
    libgstreamer1.0-0 libgstreamer-plugins-base1.0-0 libsm6 libwayland-server0 libmspack0t64 \
    && rm -rf /var/lib/apt/lists/*
COPY --from=node /usr/local/bin/node /usr/local/bin/node
COPY --from=app /app/squashfs-root /orca
USER ubuntu
ENV HOME=/tmp
WORKDIR /tmp
# a missing library then stops the build, not the first check
RUN /orca/AppRun --help >/dev/null
