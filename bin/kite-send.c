#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(int argc, char *argv[]) {
    const char *runtime = getenv("XDG_RUNTIME_DIR");
    if (!runtime || !runtime[0]) return 1;

    char path[sizeof(((struct sockaddr_un *)0)->sun_path)];
    int len = snprintf(path, sizeof(path), "%s/kite-qt", runtime);
    if (len <= 0 || (size_t)len >= sizeof(path)) return 1;

    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0) return 1;

    struct timeval tv;
    tv.tv_sec = 0;
    tv.tv_usec = 150000; // 150ms timeout
    setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof(tv));

    struct sockaddr_un addr;
    memset(&addr, 0, sizeof(addr));
    addr.sun_family = AF_UNIX;
    memcpy(addr.sun_path, path, len + 1);

    if (connect(fd, (struct sockaddr*)&addr, sizeof(addr)) < 0) {
        close(fd);
        return 1;
    }

    char msg[256];
    const char *mode = "root";
    if (argc > 1 && argv[1][0] != '-') {
        mode = argv[1];
    }

    if (argc > 1 && strcmp(argv[1], "--quit") == 0) {
        snprintf(msg, sizeof(msg), "{\"action\": \"quit\"}\n");
    } else {
        snprintf(msg, sizeof(msg), "{\"mode\": \"%s\", \"action\": \"toggle\"}\n", mode);
    }

    ssize_t w = write(fd, msg, strlen(msg));
    close(fd);
    return (w > 0) ? 0 : 1;
}
