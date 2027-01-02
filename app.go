package main

import (
	"encoding/json"
	"sync"
	"sync/atomic"
	"time"

	"auto-up-sm-pro/internal/manager"
	"auto-up-sm-pro/internal/model"
	"auto-up-sm-pro/internal/store"
)

type sseMessage struct {
	Event string
	Data  []byte
}

type App struct {
	Store              *store.Store
	Manager            *manager.Manager
	baseDir            string
	requestExit        func()
	webPortOverride    int
	socketPortOverride int

	subMu        sync.RWMutex
	subs         map[chan sseMessage]struct{}
	stateDirty   atomic.Bool
	stopCh       chan struct{}
	shutdownOnce sync.Once
}

func (a *App) SetBaseDir(dir string)   { a.baseDir = dir }
func (a *App) SetExitFunc(fn func())   { a.requestExit = fn }

func NewApp(dataDir string, webPortOverride, socketPortOverride int) (*App, error) {
	st, err := store.New(dataDir)
	if err != nil {
		return nil, err
	}
	app := &App{
		Store:              st,
		webPortOverride:    webPortOverride,
		socketPortOverride: socketPortOverride,
		subs:               make(map[chan sseMessage]struct{}),
		stopCh:             make(chan struct{}),
	}
	app.Manager = manager.New(st, app.handleEvent)
	if socketPortOverride > 0 {
		app.Manager.SetSocketPortOverride(socketPortOverride)
	}
	return app, nil
}

func (a *App) WebPort() int {
	if a.webPortOverride > 0 {
		return a.webPortOverride
	}
	p := a.Store.GetSettings().WebPort
	if p < 1024 || p > 65535 {
		return model.DefaultWebPort
	}
	return p
}

func (a *App) Start() error {
	if err := a.Manager.Start(); err != nil {
		return err
	}
	go a.statePumpLoop()
	return nil
}

func (a *App) Shutdown() {
	a.shutdownOnce.Do(func() {
		close(a.stopCh)
		if a.Manager != nil {
			a.Manager.Stop()
		}
		a.subMu.Lock()
		for ch := range a.subs {
			close(ch)
			delete(a.subs, ch)
		}
		a.subMu.Unlock()
	})
}

func (a *App) State() model.AppStateSnapshot {
	return a.Manager.Snapshot()
}

func (a *App) Subscribe() (chan sseMessage, func()) {
	ch := make(chan sseMessage, 24)
	a.subMu.Lock()
	a.subs[ch] = struct{}{}
	a.subMu.Unlock()

	cancel := func() {
		a.subMu.Lock()
		if _, ok := a.subs[ch]; ok {
			delete(a.subs, ch)
			close(ch)
		}
		a.subMu.Unlock()
	}
	return ch, cancel
}

func (a *App) handleEvent(eventName string, payload interface{}) {
	if eventName == "state" {
		a.stateDirty.Store(true)
		return
	}
	b, err := json.Marshal(payload)
	if err != nil {
		return
	}
	a.broadcast(sseMessage{Event: eventName, Data: b})
}

func (a *App) NotifyStateChanged() {
	a.stateDirty.Store(true)
}

func (a *App) statePumpLoop() {
	tk := time.NewTicker(350 * time.Millisecond)
	defer tk.Stop()
	for {
		select {
		case <-a.stopCh:
			return
		case <-tk.C:
			if !a.stateDirty.Swap(false) {
				continue
			}
			a.subMu.RLock()
			hasSubs := len(a.subs) > 0
			a.subMu.RUnlock()
			if !hasSubs {
				continue
			}
			b, err := json.Marshal(a.Manager.Snapshot())
			if err != nil {
				continue
			}
			a.broadcast(sseMessage{Event: "state", Data: b})
		}
	}
}

func (a *App) broadcast(msg sseMessage) {
	a.subMu.RLock()
	defer a.subMu.RUnlock()
	for ch := range a.subs {
		select {
		case ch <- msg:
		default:
		}
	}
}
