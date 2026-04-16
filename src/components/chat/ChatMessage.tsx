/**
 * Chat Message Component
 *
 * Renders a single chat message with role-based styling,
 * markdown rendering for assistant messages, and action buttons.
 */

import { useState, useCallback } from 'react';
import type { ChatMessage as ChatMessageType } from '../../types/chat';

// MUI Icons
import PersonOutlineIcon from '@mui/icons-material/PersonOutline';
import SmartToyOutlinedIcon from '@mui/icons-material/SmartToyOutlined';
import ContentCopyOutlinedIcon from '@mui/icons-material/ContentCopyOutlined';
import CheckOutlinedIcon from '@mui/icons-material/CheckOutlined';
import LightbulbOutlinedIcon from '@mui/icons-material/LightbulbOutlined';

interface ChatMessageProps {
  message: ChatMessageType;
  onUseAsPrompt?: (content: string) => void;
}

export function ChatMessage({ message, onUseAsPrompt }: ChatMessageProps) {
  const [copied, setCopied] = useState(false);
  const [hovered, setHovered] = useState(false);

  const isUser = message.role === 'user';
  const isAssistant = message.role === 'assistant';
  const isSystem = message.role === 'system';

  const handleCopy = useCallback(async () => {
    try {
      await navigator.clipboard.writeText(message.content);
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    } catch (error) {
      console.error('Failed to copy:', error);
    }
  }, [message.content]);

  const handleUseAsPrompt = useCallback(() => {
    if (onUseAsPrompt) {
      onUseAsPrompt(message.content);
    }
  }, [message.content, onUseAsPrompt]);

  // Simple markdown rendering for code blocks and formatting
  const renderContent = (content: string) => {
    // Handle code blocks
    const parts = content.split(/(```[\s\S]*?```)/g);

    return parts.map((part, index) => {
      if (part.startsWith('```') && part.endsWith('```')) {
        // Code block
        const codeContent = part.slice(3, -3);
        const lines = codeContent.split('\n');
        const language = lines[0]?.trim() || '';
        const code = language ? lines.slice(1).join('\n') : codeContent;

        return (
          <pre
            key={index}
            style={{
              backgroundColor: 'var(--hc-n30)',
              padding: '12px',
              borderRadius: '8px',
              overflow: 'auto',
              fontSize: '12px',
              fontFamily: 'var(--hc-font-mono)',
              margin: '8px 0',
              whiteSpace: 'pre-wrap',
              wordBreak: 'break-word',
            }}
          >
            {language && (
              <div
                style={{
                  fontSize: '10px',
                  color: 'var(--hc-text-subtle)',
                  marginBottom: '8px',
                  textTransform: 'uppercase',
                  letterSpacing: '0.05em',
                }}
              >
                {language}
              </div>
            )}
            <code>{code}</code>
          </pre>
        );
      }

      // Regular text with inline formatting
      return (
        <span key={index}>
          {part.split('\n').map((line, lineIndex, arr) => (
            <span key={lineIndex}>
              {renderInlineFormatting(line)}
              {lineIndex < arr.length - 1 && <br />}
            </span>
          ))}
        </span>
      );
    });
  };

  // Handle inline formatting like **bold**, *italic*, `code`
  const renderInlineFormatting = (text: string) => {
    // Handle inline code
    const parts = text.split(/(`[^`]+`)/g);

    return parts.map((part, index) => {
      if (part.startsWith('`') && part.endsWith('`')) {
        return (
          <code
            key={index}
            style={{
              backgroundColor: 'var(--hc-n30)',
              padding: '2px 6px',
              borderRadius: '4px',
              fontSize: '12px',
              fontFamily: 'var(--hc-font-mono)',
            }}
          >
            {part.slice(1, -1)}
          </code>
        );
      }

      // Handle bold
      const boldParts = part.split(/(\*\*[^*]+\*\*)/g);
      return boldParts.map((boldPart, boldIndex) => {
        if (boldPart.startsWith('**') && boldPart.endsWith('**')) {
          return (
            <strong key={`${index}-${boldIndex}`}>
              {boldPart.slice(2, -2)}
            </strong>
          );
        }

        // Handle italic
        const italicParts = boldPart.split(/(\*[^*]+\*)/g);
        return italicParts.map((italicPart, italicIndex) => {
          if (italicPart.startsWith('*') && italicPart.endsWith('*') && !italicPart.startsWith('**')) {
            return (
              <em key={`${index}-${boldIndex}-${italicIndex}`}>
                {italicPart.slice(1, -1)}
              </em>
            );
          }
          return <span key={`${index}-${boldIndex}-${italicIndex}`}>{italicPart}</span>;
        });
      });
    });
  };

  if (isSystem) {
    return (
      <div
        style={{
          padding: '8px 12px',
          backgroundColor: 'var(--hc-primary-subtle)',
          borderRadius: '8px',
          fontSize: '12px',
          color: 'var(--hc-primary)',
          textAlign: 'center',
          fontStyle: 'italic',
        }}
      >
        {message.content}
      </div>
    );
  }

  return (
    <div
      style={{
        display: 'flex',
        flexDirection: isUser ? 'row-reverse' : 'row',
        alignItems: 'flex-start',
        gap: '12px',
        padding: '8px 0',
      }}
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
    >
      {/* Avatar */}
      <div
        style={{
          width: '32px',
          height: '32px',
          borderRadius: '50%',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          backgroundColor: isUser ? 'var(--hc-primary)' : 'var(--hc-n30)',
          color: isUser ? 'white' : 'var(--hc-text-subtle)',
          flexShrink: 0,
        }}
      >
        {isUser ? (
          <PersonOutlineIcon sx={{ fontSize: 18 }} />
        ) : (
          <SmartToyOutlinedIcon sx={{ fontSize: 18 }} />
        )}
      </div>

      {/* Message content */}
      <div
        style={{
          flex: 1,
          maxWidth: 'calc(100% - 44px)',
        }}
      >
        <div
          style={{
            padding: '12px 16px',
            backgroundColor: isUser ? 'var(--hc-primary)' : 'var(--hc-bg-card)',
            color: isUser ? 'white' : 'var(--hc-text)',
            borderRadius: isUser ? '16px 16px 4px 16px' : '16px 16px 16px 4px',
            border: isUser ? 'none' : '1px solid var(--hc-border)',
            fontSize: '14px',
            lineHeight: 1.6,
            position: 'relative',
          }}
        >
          {renderContent(message.content)}

          {/* Streaming indicator */}
          {message.isStreaming && (
            <span
              style={{
                display: 'inline-block',
                width: '8px',
                height: '16px',
                backgroundColor: 'var(--hc-primary)',
                marginLeft: '4px',
                animation: 'blink 1s infinite',
              }}
            />
          )}
        </div>

        {/* Action buttons (only for assistant messages) */}
        {isAssistant && hovered && !message.isStreaming && (
          <div
            style={{
              display: 'flex',
              gap: '4px',
              marginTop: '4px',
              opacity: hovered ? 1 : 0,
              transition: 'opacity 0.15s ease',
            }}
          >
            <button
              onClick={handleCopy}
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: '4px',
                padding: '4px 8px',
                fontSize: '11px',
                color: 'var(--hc-text-subtle)',
                backgroundColor: 'transparent',
                border: 'none',
                borderRadius: '4px',
                cursor: 'pointer',
                transition: 'all 0.15s ease',
              }}
              title="Copy to clipboard"
            >
              {copied ? (
                <>
                  <CheckOutlinedIcon sx={{ fontSize: 14 }} />
                  Copied
                </>
              ) : (
                <>
                  <ContentCopyOutlinedIcon sx={{ fontSize: 14 }} />
                  Copy
                </>
              )}
            </button>

            {onUseAsPrompt && (
              <button
                onClick={handleUseAsPrompt}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: '4px',
                  padding: '4px 8px',
                  fontSize: '11px',
                  color: 'var(--hc-text-subtle)',
                  backgroundColor: 'transparent',
                  border: 'none',
                  borderRadius: '4px',
                  cursor: 'pointer',
                  transition: 'all 0.15s ease',
                }}
                title="Use this as a prompt template"
              >
                <LightbulbOutlinedIcon sx={{ fontSize: 14 }} />
                Use as prompt
              </button>
            )}
          </div>
        )}
      </div>
    </div>
  );
}

// Add CSS animation for streaming cursor
const style = document.createElement('style');
style.textContent = `
  @keyframes blink {
    0%, 50% { opacity: 1; }
    51%, 100% { opacity: 0; }
  }
`;
if (!document.head.querySelector('style[data-chat-message]')) {
  style.setAttribute('data-chat-message', 'true');
  document.head.appendChild(style);
}

export default ChatMessage;
