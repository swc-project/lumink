ARG BASE=busybox:1.37
FROM ${BASE} AS page
ARG NOTICE="Café ouvert"
WORKDIR /public
# Keep a plain copy for clients without gzip support.
RUN printf '<p>%s</p>\n' "$NOTICE" > index.html && \
    gzip -c index.html > index.html.gz

FROM ${BASE}
ENV WEB_ROOT=/www
WORKDIR ${WEB_ROOT}
COPY --from=page /public/ ./
USER 65534:65534
EXPOSE 8080
CMD ["httpd", "-f", "-p", "8080"]
