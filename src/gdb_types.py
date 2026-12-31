# gcc-go ve Zig dilimlerini öğeleriyle, metinlerini bellek adresi olmadan gösterir.
import gdb


class Slice:
    """Dilim: adresin ve uzunluğun tutulduğu alanlar."""

    def __init__(self, value, data, count):
        self.data, self.count = value[data], int(value[count])

    def to_string(self):
        return "len %d" % self.count

    def children(self):
        # Bozuk ya da henüz kurulmamış dilimde uzunluk anlamsız olabilir.
        count = min(max(self.count, 0), 1000)
        for i in range(count):
            yield "[%d]" % i, (self.data + i).dereference()

    def display_hint(self):
        return "array"


class Text:
    """Metin: adres ve bayt uzunluğu; sonunda sıfır yoktur."""

    def __init__(self, value, data, count):
        self.data, self.count = value[data], int(value[count])

    def to_string(self):
        count = min(max(self.count, 0), 1000)
        if count == 0:
            return '""'
        kind = gdb.lookup_type("uint8")
        data = self.data.cast(kind.pointer())
        raw = bytes(int(data[i]) for i in range(count))
        # Tırnak, metnin `12` gibi bir sayıyla karışmasını önler.
        return '"%s"' % raw.decode("utf-8", "replace")


def find(value):
    kind = value.type.strip_typedefs()
    if kind.code == gdb.TYPE_CODE_STRUCT:
        names = [f.name for f in kind.fields()]
        if names == ["__values", "__count", "__capacity"]:
            return Slice(value, "__values", "__count")
        if names == ["__data", "__length"]:
            return Text(value, "__data", "__length")
        if names == ["ptr", "len"]:
            # Zig'de metin de bayt dilimidir.
            item = value["ptr"].type.strip_typedefs().target().strip_typedefs()
            show = Text if item.sizeof == 1 and item.code == gdb.TYPE_CODE_INT else Slice
            return show(value, "ptr", "len")
    return None


gdb.pretty_printers.append(find)
