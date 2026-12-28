-- Run from the repository root with a Lua 5.1 interpreter.
-- Minimal SDK doubles exercise file parsing, pairing, existing catalog
-- matching and the resulting collection layout without opening Lightroom.
local data = "Prelight\t1\tTravel\n" ..
    "1\tpick\tC:\\Trip\\A.ARW\tC:\\Trip\\A.JPG\n" ..
    "1\ttake\tC:\\Trip\\B.ARW\tC:\\Trip\\B.JPG\n" ..
    "2\tpick\t\tC:\\Trip\\C.JPG\n" ..
    "2\ttake\tC:\\Trip\\D.ARW\t\n"
local info = dofile("Prelight.lrplugin/Info.lua")
-- File and Library have separate Plug-in Extras submenus.
for _, key in ipairs({"LrExportMenuItems", "LrLibraryMenuItems"}) do
    local item = assert(info[key] and info[key][1], "Missing menu registration: " .. key)
    assert(item.title == "Import Prelight groups..." and item.file == "Import.lua", key)
end
local script = "Prelight.lrplugin/" .. info.LrLibraryMenuItems[1].file
local collections, active, errorText, missing, wrote, rawMissing = {}, nil, nil, nil, false, nil
local catalog = {}
function catalog:findPhotoByPath(path)
    if path ~= missing and path ~= rawMissing then return path end
end
function catalog:withWriteAccessDo(_, fn)
    wrote = true
    fn()
end
function catalog:createCollectionSet(name, parent, reuse)
    assert(not reuse)
    return name
end
function catalog:createCollection(name, parent, reuse)
    assert(not reuse and parent)
    return {addPhotos=function(_, photos) collections[name] = photos end, name=name}
end
function catalog:setActiveSources(items) active=items[1].name end
local modules = {
    LrTasks={ startAsyncTask=function(fn)fn()end, pcall=pcall },
    LrDialogs={
        runOpenPanel=function()return {"manifest"}end,
        confirm=function()return "ok"end,
        message=function(title, message)errorText=title .. message end
    },
    LrApplication={activeCatalog=function()return catalog end},
    LrFileUtils={readFile=function() return data end},
    LrPathUtils={leafName=function(p)return p:match("[^\\]+$") end},
}
function import(key) return assert(modules[key]) end
dofile(script)
assert(not errorText,errorText)
assert(active == "Best shots" and #collections[active] == 2)
assert(collections[active][1] == "C:\\Trip\\A.ARW")
assert(#collections["Other takes"] == 2)
assert(#collections["0001 - A.ARW"] == 2)
assert(#collections["0002 - C.JPG"] == 2)
rawMissing = "C:\\Trip\\B.ARW"
dofile(script)
assert(collections["Other takes"][1]=="C:\\Trip\\B.JPG")
rawMissing = "C:\\Trip\\A.ARW"
collections = {}
dofile(script)
assert(collections["Best shots"][1] == "C:\\Trip\\A.JPG")
assert(collections["0001 - A.JPG"][1] == "C:\\Trip\\A.JPG")
missing = "C:\\Trip\\D.ARW"
wrote = false
dofile(script)
assert(not wrote and errorText:match("missing"))
data = "bad header"
errorText=nil
dofile(script)
assert(not wrote and errorText)
if realManifest then
    data = realManifest
    errorText, missing, rawMissing = nil,nil,nil
    collections = {}
    dofile(script)
    assert(not errorText, errorText)
    local count=0
    for _ in pairs(collections) do count=count+1 end
    assert(count==#collections["Best shots"]+2)
    print("Validated "..#collections["Best shots"].." picks and "..#collections["Other takes"].." other takes")
end
local photos = {}
function catalog:findPhotoByPath(path)
    if not photos[path] then
        photos[path] = {
            rating = path == "A.JPG" and 3 or 0,
            getRawMetadata = function(self, key) return self[key] end,
            setRawMetadata = function(self, key, value) self[key] = value end,
        }
    end
    return photos[path]
end
data = "Prelight\t2\tstars\tTravel\n" ..
    "5\t1\tpick\t\tA.JPG\n2\t1\ttake\t\tB.JPG\n" ..
    "?\t0\ttake\t\tC.JPG\n4\t0\ttake\t\tD.JPG\n0\t0\ttake\t\tE.JPG\n"
collections, errorText = {}, nil
dofile(script)
assert(not errorText, errorText)
assert(active == "Edit first" and #collections[active] == 2)
assert(#collections.Keepers == 3 and #collections.Alternatives == 1)
assert(#collections["Needs review"] == 1 and #collections["Other takes"] == 1)
assert(photos["A.JPG"].rating == 3 and photos["B.JPG"].rating == 2)
assert(photos["D.JPG"].rating == 4 and photos["C.JPG"].rating == 0)
data = "Prelight\t2\tsets\tTravel\n4\t0\ttake\t\tF.JPG\n"
collections = {}
dofile(script)
assert(not errorText, errorText)
assert(#collections.Keepers == 1 and photos["F.JPG"].rating == 0)
assert(not collections["Best shots"])
print("Lightroom plug-in contract tests passed")
