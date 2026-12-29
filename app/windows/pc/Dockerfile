# The disk of the PC in ../pc.sh: Wine, and a kernel of its own.
FROM denkink-wine
RUN apt-get update && apt-get install -y --no-install-recommends linux-image-amd64 initramfs-tools iproute2 \
 && rm -rf /var/lib/apt/lists/*
COPY start.sh /start.sh
RUN chmod +x /start.sh
