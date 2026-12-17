FROM python:3.13-slim
# Everything the community scrapers ask for, so nothing is installed at run time.
RUN pip install --no-cache-dir --disable-pip-version-check requests lxml beautifulsoup4 cloudscraper curl_cffi algoliasearch pillow fastbencode
COPY scraperd /usr/local/bin/scraperd
RUN ln -s scraperd /usr/local/bin/boxed-python
USER 65534:65534
ENV HOME=/tmp PYTHONDONTWRITEBYTECODE=1
ENTRYPOINT ["scraperd"]
