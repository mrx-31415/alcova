# Installs the hostile scraper in the test box and runs it.
echo '{"id":1,"scraper":"Evil","type":"SCENE","url":"http://evil.test/"}' | docker run --rm -i --network snx-box --read-only --tmpfs /tmp:size=64m --cap-drop ALL --security-opt no-new-privileges --pids-limit 256 --memory 1g --memory-swap 1g -e HTTP_PROXY=http://snx-egress:3128 -e HTTPS_PROXY=http://snx-egress:3128 -v $PWD/box:/scrapers alcova-scraperd 2>&1 | python3 -c "import sys,json
for l in sys.stdin:
    try: print(json.loads(l)['result']['title'])
    except Exception: print(l[:300])"
