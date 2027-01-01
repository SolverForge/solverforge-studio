// Emscripten runs this before Qt reads fonts, preferences or chat drafts.
// A different named volume on the same origin must never reopen this cache.
Module['preRun'] = Module['preRun'] || [];
Module['preRun'].push(() => {
    if (location.search !== '?workspace') return;
    addRunDependency('studio-storage');
    const finish = error => {
        if (error) console.warn('Studio: local changes will not survive reload.', error);
        removeRunDependency('studio-storage');
    };
    fetch('/api/volume', {cache:'no-store', redirect:'error'})
        .then(response => response.ok ? response.text() : Promise.reject(Error('Workspace unavailable')))
        .then(id => {
            if (!/^req-[a-f0-9]{32}$/.test(id)) throw Error('Invalid volume identity');
            const path = '/studio-' + id;
            FS.mkdir(path);
            FS.mount(IDBFS, {autoPersist:true}, path);
            ENV['XDG_DATA_HOME'] = path;
            FS.syncfs(true, finish);
        }).catch(finish);
});
