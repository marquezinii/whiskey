# Fetches what the package carries but the build does not make, each from where its maker
# publishes it and checked by its SHA-256, into one folder for scripts\package.ps1:
#
#   D3D12\D3D12Core.dll, D3D12\d3d12SDKLayers.dll   Microsoft's Agility SDK (nuget.org)
#   SDL3.dll                                        SDL (its releases on GitHub)
#   msvcp140.dll, vcruntime140.dll, vcruntime140_1.dll   Microsoft's Visual C++ runtime, as this PC has it
#
#   scripts\redist.ps1 -Out <folder>
param([Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

# The Agility SDK's version is the one the layer exports (apps\whiskey\src\agility.rs: 620).
$archives = @(
    @{
        name = 'd3d12'
        url = 'https://api.nuget.org/v3-flatcontainer/microsoft.direct3d.d3d12/1.620.2/microsoft.direct3d.d3d12.1.620.2.nupkg'
        sha256 = '70489669C2BBEAF318B62D72B0AC3E753D521387BFC848C9763791C4E920BFCC'
        files = @(
            @{ from = 'build\native\bin\x64\D3D12Core.dll'; to = 'D3D12\D3D12Core.dll' }
            @{ from = 'build\native\bin\x64\d3d12SDKLayers.dll'; to = 'D3D12\d3d12SDKLayers.dll' }
        )
    }
    @{
        name = 'sdl'
        url = 'https://github.com/libsdl-org/SDL/releases/download/release-3.4.20/SDL3-3.4.20-win32-x64.zip'
        sha256 = '368BED8B24E44AD9EA372990814F2343FCFB9E468ABB7F8F4A3BC146C7304752'
        files = @(@{ from = 'SDL3.dll'; to = 'SDL3.dll' })
    }
)

$work = Join-Path ([IO.Path]::GetTempPath()) "whiskey-redist-$([guid]::NewGuid().ToString('N'))"
New-Item -ItemType Directory -Force $work, $Out, (Join-Path $Out 'D3D12') | Out-Null
try {
    foreach ($a in $archives) {
        $zip = Join-Path $work "$($a.name).zip"
        & curl.exe --location --fail --silent --show-error --retry 3 --proto '=https' --output $zip $a.url
        if ($LASTEXITCODE -ne 0) { throw "$($a.url) was not downloaded" }
        $got = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash
        if ($got -ne $a.sha256) { throw "$($a.name): its SHA-256 is $got, not $($a.sha256)" }
        $dir = Join-Path $work $a.name
        Expand-Archive -LiteralPath $zip -DestinationPath $dir
        foreach ($f in $a.files) {
            Copy-Item -LiteralPath (Join-Path $dir $f.from) -Destination (Join-Path $Out $f.to) -Force
        }
    }
    foreach ($dll in 'msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') {
        Copy-Item -LiteralPath (Join-Path $env:SystemRoot "System32\$dll") -Destination (Join-Path $Out $dll) -Force
    }
}
finally {
    Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
}
Write-Host "redistributables in $Out"
