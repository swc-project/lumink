# Service settings

```ini
[server]
host = "api.example.org" ; public endpoint
port = 8080
banner = "你好 #1"
```

```dotenv
export HOST=api.example.org
PORT=8080
URL="https://${HOST}:${PORT}"
LABEL="${REGION}${ZONE}" # adjacent references
LITERAL='${REGION}${ZONE}'
```

```shell
echo "${HOST}:${PORT}"
```

```scss
$accent: #369;
.notice:hover { color: $accent; }
```
