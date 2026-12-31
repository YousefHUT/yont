# gcc-go'nun dilimlerini öğeleriyle, metinlerini bellek adresi olmadan gösterir.
import gdb


class Slice:
    """Go dilimi: adres, uzunluk ve kapasite."""

    def __init__(self, value):
        self.value = value

    def to_string(self):
        return "len %d cap %d" % (int(self.value["__count"]), int(self.value["__capacity"]))

    def children(self):
        # Bozuk ya da henüz kurulmamış dilimde uzunluk anlamsız olabilir.
        count = min(max(int(self.value["__count"]), 0), 1000)
        for i in range(count):
            yield "[%d]" % i, (self.value["__values"] + i).dereference()

    def display_hint(self):
        return "array"


class Text:
    """Go metni: adres ve bayt uzunluğu; sonunda sıfır yoktur."""

    def __init__(self, value):
        self.value = value

    def to_string(self):
        count = min(max(int(self.value["__length"]), 0), 1000)
        if count == 0:
            return '""'
        kind = gdb.lookup_type("uint8")
        data = self.value["__data"].cast(kind.pointer())
        raw = bytes(int(data[i]) for i in range(count))
        # Tırnak, metnin `12` gibi bir sayıyla karışmasını önler.
        return '"%s"' % raw.decode("utf-8", "replace")


def find(value):
    kind = value.type.strip_typedefs()
    if kind.code == gdb.TYPE_CODE_STRUCT:
        names = [f.name for f in kind.fields()]
        if names == ["__values", "__count", "__capacity"]:
            return Slice(value)
        if names == ["__data", "__length"]:
            return Text(value)
    return None


gdb.pretty_printers.append(find)
