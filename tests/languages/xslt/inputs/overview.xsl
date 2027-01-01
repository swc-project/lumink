<xsl:stylesheet version="1.0"
                xmlns:xsl="http://www.w3.org/1999/XSL/Transform">
  <xsl:output method="html" encoding="UTF-8"/>
  <xsl:param name="threshold" select="1.2"/>

  <xsl:template match="/tide">
    <section lang="fr">
      <h2><xsl:value-of select="port"/> — <xsl:value-of select="@date"/></h2>
      <xsl:for-each select="mark[@height &lt; $threshold]">
        <p class="{@kind}">
          <time datetime="{../@date}T{@at}"><xsl:value-of select="@at"/></time>
          <xsl:value-of select="concat(' — ', @height, ' m')"/>
        </p>
      </xsl:for-each>
    </section>
  </xsl:template>
</xsl:stylesheet>
