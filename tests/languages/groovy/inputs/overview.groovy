def kgPerBag = 10
def stock = [clay: 12, glaze: 5]
def order = '''clay ×3
glaze ×2
clay ×4'''

// A material can occur on several lines of the slip.
(order =~ /(\w+) ×(\d+)/).each { ignored, material, count ->
    stock[material] -= count.toInteger()
}

if (stock.clay < 6) println("Reorder clay: $stock.clay bags left")
stock.each { material, left ->
    println "$material: ${left * kgPerBag} kg left"
}
