package main

import (
	"context"
	"flag"
	"fmt"
	"net"
	"net/http"
	"os"
	"os/signal"
	"path/filepath"
	"syscall"
	"time"

	"auto-up-sm-pro/internal/desktop"
)

func main() {
	dataDirFlag := flag.String("data-dir", "", "Thư mục lưu dữ liệu (mặc định: ./data cạnh file exe)")
	noBrowser := flag.Bool("no-browser", false, "Không tự mở cửa sổ Web QLTK khi khởi động")
	noTray := flag.Bool("no-tray", false, "Chạy chế độ dịch vụ không mở khay hệ thống (dùng cho test)")
	webPortFlag := flag.Int("web-port", 0, "Ghi đè cổng Web QLTK (mặc định theo settings.json / 20309)")
	socketPortFlag := flag.Int("socket-port", 0, "Ghi đè cổng Socket Hub (mặc định theo settings.json / 20308)")
	flag.Parse()

	exePath, _ := os.Executable()
	baseDir := filepath.Dir(exePath)
	if wd, err := os.Getwd(); err == nil {
		if _, err := os.Stat(filepath.Join(wd, "game")); err == nil {
			baseDir = wd
		}
	}
	dataDir := *dataDirFlag
	if dataDir == "" {
		dataDir = filepath.Join(baseDir, "data")
	}

	var singleHandle uintptr
	if !*noTray {
		h, ok := desktop.AcquireSingleInstance("Global\\MODX_AutoUpSMPro_v250_SingleInstance")
		if !ok {
			desktop.OpenAppWindow(desktop.DefaultWebURL)
			return
		}
		singleHandle = h
		defer desktop.ReleaseSingleInstance(singleHandle)
	}

	app, err := NewApp(dataDir, *webPortFlag, *socketPortFlag)
	if err != nil {
		fmt.Fprintf(os.Stderr, "Lỗi khởi tạo dữ liệu: %v\n", err)
		os.Exit(1)
	}
	app.SetBaseDir(baseDir)
	if err := app.Start(); err != nil {
		fmt.Fprintf(os.Stderr, "Lỗi khởi động Socket Hub: %v\n", err)
		os.Exit(1)
	}

	webPort := app.WebPort()
	listenAddr := fmt.Sprintf("127.0.0.1:%d", webPort)
	ln, err := net.Listen("tcp", listenAddr)
	if err != nil {
		fmt.Fprintf(os.Stderr, "Không thể mở cổng Web %s: %v\n", listenAddr, err)
		app.Shutdown()
		os.Exit(1)
	}

	srv := &http.Server{
		Handler:           app.HTTPHandler(),
		ReadHeaderTimeout: 10 * time.Second,
	}
	go func() {
		_ = srv.Serve(ln)
	}()

	webURL := fmt.Sprintf("http://127.0.0.1:%d", webPort)
	if !*noBrowser {
		go func() {
			time.Sleep(250 * time.Millisecond)
			desktop.OpenAppWindow(webURL)
		}()
	}

	shutdownOnce := func() {
		ctx, cancel := context.WithTimeout(context.Background(), 3*time.Second)
		defer cancel()
		_ = srv.Shutdown(ctx)
		app.Shutdown()
	}

	sigCh := make(chan os.Signal, 1)
	signal.Notify(sigCh, os.Interrupt, syscall.SIGTERM)

	if *noTray {
		app.SetExitFunc(func() {
			shutdownOnce()
			os.Exit(0)
		})
		<-sigCh
		shutdownOnce()
		return
	}

	app.SetExitFunc(func() {
		desktop.RequestTrayQuit()
	})
	go func() {
		<-sigCh
		desktop.RequestTrayQuit()
	}()

	iconPath := filepath.Join(baseDir, "build", "appicon.ico")
	desktop.RunTrayLoop(desktop.TrayCallbacks{
		Tooltip:     desktop.DefaultTrayTitle,
		OpenUILabel: fmt.Sprintf("Mở bảng QLTK (%s)", webURL),
		IconPath:    iconPath,
		OnOpenUI: func() {
			desktop.OpenAppWindow(webURL)
		},
		OnStopAll: func() {
			app.Manager.StopAll("dừng từ khay hệ thống")
		},
		OnQuit: shutdownOnce,
	})
}
