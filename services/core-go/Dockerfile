FROM golang:1.24-alpine AS builder

WORKDIR /src

COPY go.mod go.sum ./
RUN go mod download

COPY . .
RUN CGO_ENABLED=0 GOOS=linux go build -trimpath -ldflags="-s -w" -o /out/jarvisd ./cmd/jarvisd

FROM alpine:3.21

RUN apk add --no-cache ca-certificates && adduser -D -H -u 10001 jarvis

COPY --from=builder /out/jarvisd /usr/local/bin/jarvisd

USER jarvis

ENTRYPOINT ["/usr/local/bin/jarvisd"]
