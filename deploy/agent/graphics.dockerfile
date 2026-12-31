# Graphics tools, joined into Dockerfile above its entrypoint for a repository whose environment asks for them:
# Chromium for headless browser work and Blender for modelling and rendering, with the libraries both draw through.
# controllerd builds the joined file as its own image, so sandboxes without graphics stay small.
USER root

RUN apt-get update \
 && apt-get install -y --no-install-recommends chromium fonts-liberation xvfb xz-utils \
    libgl1 libgl1-mesa-dri libegl1 libx11-6 libxi6 libxxf86vm1 libxfixes3 libxrender1 libxkbcommon0 libsm6 libice6 \
 && rm -rf /var/lib/apt/lists/*

# Chromium's own sandbox needs rights a Hestia sandbox drops, and the container is the boundary here, so it starts
# without one. Tools that take a browser's path (Puppeteer, Karma) are pointed at this.
RUN printf '#!/bin/sh\nexec /usr/bin/chromium --no-sandbox "$@"\n' > /usr/local/bin/hestia-chromium \
 && chmod 755 /usr/local/bin/hestia-chromium

# Blender from blender.org, checked against the checksum it publishes for this release.
ARG BLENDER_SERIES=5.1
ARG BLENDER_VERSION=5.1.2
ARG BLENDER_SHA256=aaccb355f50183979b698bcce7467103a76261b5fa59f4972295842662a285fb
RUN curl -fsSL "https://download.blender.org/release/Blender${BLENDER_SERIES}/blender-${BLENDER_VERSION}-linux-x64.tar.xz" -o /tmp/blender.tar.xz \
 && echo "${BLENDER_SHA256}  /tmp/blender.tar.xz" | sha256sum -c - \
 && mkdir /opt/blender \
 && tar -xJf /tmp/blender.tar.xz -C /opt/blender --strip-components=1 \
 && rm /tmp/blender.tar.xz \
 && ln -s /opt/blender/blender /usr/local/bin/blender

ENV HESTIA_GRAPHICS=1 CHROME_BIN=/usr/local/bin/hestia-chromium PUPPETEER_EXECUTABLE_PATH=/usr/local/bin/hestia-chromium
