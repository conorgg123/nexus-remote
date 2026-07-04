FROM golang:1.21-alpine AS build
WORKDIR /src
COPY . .
RUN go build -o /fabric
FROM alpine:3.20
COPY --from=build /fabric /fabric
EXPOSE 18082
ENTRYPOINT ["/fabric"]
