FROM archlinux:latest

RUN pacman -Syu --noconfirm --needed \
        base-devel clang lld mold rsync git rustup cargo-deny \
        fontconfig freetype2 wayland libxkbcommon libxkbcommon-x11 libxcb \
        vulkan-icd-loader vulkan-swrast mesa xorg-server-xvfb \
    && pacman -Scc --noconfirm

ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/cache/cargo
COPY rust-toolchain.toml /tmp/toolchain/rust-toolchain.toml
RUN cd /tmp/toolchain && rustup toolchain install

COPY --chmod=755 docker/sanat-linux.sh /usr/local/bin/sanat-linux
WORKDIR /work
ENTRYPOINT ["sanat-linux"]
CMD ["check"]
