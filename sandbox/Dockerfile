# The jelly's own computer: one fresh copy per task, with a shell, its own files in /workspace, and a real browser.

FROM python:3.12-slim-bookworm

RUN apt-get update \
    && apt-get install -y --no-install-recommends git curl ca-certificates nodejs npm jq \
    && rm -rf /var/lib/apt/lists/*

ENV PLAYWRIGHT_BROWSERS_PATH=/opt/browsers
RUN pip install --no-cache-dir playwright==1.48.0 requests beautifulsoup4 \
    && playwright install --with-deps chromium \
    && chmod -R a+rx /opt/browsers

COPY browser.py /opt/jelly/browser.py

RUN useradd --create-home --shell /bin/bash jelly \
    && mkdir -p /workspace/inputs /workspace/out \
    && chown -R jelly:jelly /workspace

USER jelly
WORKDIR /workspace

CMD ["sleep", "infinity"]
