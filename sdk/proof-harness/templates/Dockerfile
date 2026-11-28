# Only trusted environment inputs and the trusted, separately built checker
# enter this image. Candidate sources are mounted as read-only data at runtime.
FROM ubuntu:24.04
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl git libgmp10 zstd \
    gcc libc6-dev libcap-dev meson ninja-build pkg-config xz-utils debianutils \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --uid 65532 --create-home --home-dir /opt/verifier verifier \
    && mkdir -p /opt/lean-workspace /run/user && chown verifier:verifier /opt/lean-workspace
# Pinned bubblewrap release, matching lean-eval's sandbox requirement.
# Installation approach: leanprover/lean-eval scripts/install_bwrap.sh at
# f03b744959aac50ab1dd8ee2d4dd4397df5d4e6f (Apache-2.0).
RUN curl -fsSL https://github.com/containers/bubblewrap/releases/download/v0.12.0/bubblewrap-0.12.0.tar.xz -o /tmp/bwrap.tar.xz \
    && echo '9760d007363e3abba7c747489910f9f82d9fca53ba3bd3282e396fa3c97a3314  /tmp/bwrap.tar.xz' | sha256sum -c - \
    && tar -xJf /tmp/bwrap.tar.xz -C /tmp \
    && meson setup /tmp/bwrap-build /tmp/bubblewrap-0.12.0 -Dselinux=disabled -Dman=disabled -Dbash_completion=disabled -Dzsh_completion=disabled -Dtests=false \
    && ninja -C /tmp/bwrap-build \
    && install -m 0755 /tmp/bwrap-build/bwrap /usr/local/bin/bwrap \
    && rm -rf /tmp/bwrap.tar.xz /tmp/bwrap-build /tmp/bubblewrap-0.12.0
RUN touch /usr/local/bin/mathesis-proof-harness
USER 65532:65532
ENV HOME=/opt/verifier
ENV PATH=/opt/verifier/.elan/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
WORKDIR /opt/lean-workspace
COPY --chown=65532:65532 environment/lean-toolchain environment/lakefile.toml environment/lake-manifest.json ./
RUN curl -fsSL https://github.com/leanprover/elan/releases/download/v4.2.1/elan-x86_64-unknown-linux-gnu.tar.gz -o /tmp/elan.tar.gz \
    && tar -xzf /tmp/elan.tar.gz -C /tmp \
    && /tmp/elan-init -y --no-modify-path --default-toolchain none \
    && elan toolchain install "$(cat lean-toolchain)" \
    && rm /tmp/elan.tar.gz /tmp/elan-init \
    && lake exe cache get \
    && proof_toolchain_dir=$(sed -e 's@/@--@g' -e 's@:@---@g' lean-toolchain) \
    && test -x "/opt/verifier/.elan/toolchains/$proof_toolchain_dir/bin/nanoda_bin" \
    && test -x "/opt/verifier/.elan/toolchains/$proof_toolchain_dir/bin/leanexport" \
    && test -f .lake/packages/mathlib/.lake/build/lib/lean/Mathlib.olean
ENTRYPOINT ["/usr/local/bin/mathesis-proof-harness"]
