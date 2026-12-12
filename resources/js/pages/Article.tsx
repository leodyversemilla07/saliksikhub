import { Authors, type Article } from '@/components/publications';
import { buttonVariants } from '@/components/ui/button';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';

export default function ArticlePage({
    journal,
    article,
    version,
    galleys,
}: {
    journal: Journal;
    article: Article;
    version: string | null;
    galleys: { id: number; label: string; locale: string }[];
}) {
    const articleUrl = article.slug && `/manuscripts/${encodeURIComponent(article.slug)}`;
    return (
        <JournalLayout journal={journal} title={article.title}>
            <article className="max-w-3xl">
                <h1 className="font-serif text-5xl">{article.title}</h1>
                <p className="mt-4 text-muted-foreground">
                    <Authors authors={article.authors} />
                </p>
                {article.publication_date && (
                    <p className="mt-2 text-sm text-muted-foreground">{article.publication_date}</p>
                )}
                {version && <p className="mt-2 text-sm text-muted-foreground">Version {version}</p>}
                {article.doi && (
                    <p className="mt-3">
                        <a
                            className="underline"
                            href={`https://doi.org/${article.doi.split('/').map(encodeURIComponent).join('/')}`}
                        >
                            {article.doi}
                        </a>
                    </p>
                )}
                {article.has_pdf && articleUrl && (
                    <div className="mt-5 flex flex-wrap gap-2">
                        {galleys.length ? (
                            galleys.map((galley) => (
                                <a
                                    key={galley.id}
                                    href={`${articleUrl}/galleys/${galley.id}`}
                                    hrefLang={galley.locale}
                                    className={buttonVariants({ variant: 'outline' })}
                                >
                                    {galley.label}
                                </a>
                            ))
                        ) : (
                            <a href={`${articleUrl}/pdf`} className={buttonVariants({ variant: 'outline' })}>
                                Read PDF
                            </a>
                        )}
                    </div>
                )}
                <h2 className="mb-3 mt-8 font-serif text-3xl">Abstract</h2>
                <p className="whitespace-pre-wrap">{article.abstract}</p>
                {article.keywords && (
                    <p className="mt-6">
                        <strong>Keywords </strong>
                        {article.keywords}
                    </p>
                )}
            </article>
        </JournalLayout>
    );
}
